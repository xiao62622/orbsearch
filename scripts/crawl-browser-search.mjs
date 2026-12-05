import { parseArgs } from "node:util";
import { chromium, errors } from "playwright-core";

const engines = {
  chrome: {
    channel: "chrome",
    browser: "Google Chrome",
    name: "Google",
    endpoint: "https://www.google.com/search",
    hosts: ["www.google.com", "google.com"],
    links: "#search a:has(h3), #rso a:has(h3)",
    block: ".tF2Cxc, .g, .MjjYud, .Gx5Zad",
    title: "h3",
    snippet: ".VwiC3b, .IsZvec, .st",
    noResults: "#topstuff .med, #botstuff .med",
    noResultsText: /did not match any documents|no results found|找不到和您查询|没有找到.*结果/i,
  },
  edge: {
    channel: "msedge",
    browser: "Microsoft Edge",
    name: "Bing",
    endpoint: "https://www.bing.com/search",
    hosts: ["www.bing.com", "cn.bing.com", "bing.com"],
    links: "#b_results .b_algo h2 a",
    block: ".b_algo",
    snippet: ".b_caption p, .b_lineclamp2, .b_lineclamp3, .b_snippet, p",
    noResults: "#b_results .b_no",
  },
};

const BLOCKED_PAGE = [
  "#captcha-form, #b_captcha, #b_captcha_container, #bnp_captcha",
  'iframe[src*="/recaptcha/"], form[action*="consent.google.com"]',
].join(", ");

const USAGE = `Usage: npm run --silent crawl:search -- "search query" [options]

  --browser <both|chrome|edge>  Browser to launch (default: both)
  --limit <1-20>               Maximum results per browser (default: 10)
  --help                       Show this help`;

function readOptions(args) {
  const { values, positionals } = parseArgs({
    args,
    allowPositionals: true,
    options: {
      browser: { type: "string", default: "both" },
      limit: { type: "string", default: "10" },
      help: { type: "boolean", short: "h" },
    },
  });
  if (values.help) return null;

  const query = positionals[0]?.trim();
  if (!query || positionals.length !== 1) {
    throw new Error("Pass one non-empty search query in quotes.");
  }
  if (values.browser !== "both" && !Object.hasOwn(engines, values.browser)) {
    throw new Error("--browser must be both, chrome, or edge.");
  }
  const limit = Number(values.limit);
  if (!/^\d+$/.test(values.limit) || limit < 1 || limit > 20) {
    throw new Error("--limit must be an integer from 1 to 20.");
  }

  return {
    query,
    browsers: values.browser === "both" ? Object.keys(engines) : [values.browser],
    limit,
  };
}

function resultUrl(href, baseUrl, hosts) {
  try {
    let url = new URL(href, baseUrl);
    if (hosts.includes(url.hostname) && url.pathname === "/url") {
      const destination = url.searchParams.get("url") || url.searchParams.get("q");
      if (!destination) return null;
      url = new URL(destination);
    } else if (hosts.includes(url.hostname) && url.pathname === "/ck/a") {
      const destination = url.searchParams.get("u");
      if (!destination?.startsWith("a1")) return null;
      url = new URL(Buffer.from(destination.slice(2), "base64url").toString("utf8"));
    }

    if (!/^https?:$/.test(url.protocol) || url.username || url.password) return null;
    if (hosts.includes(url.hostname) && url.pathname === "/search") return null;
    return url.href;
  } catch {
    return null;
  }
}

async function crawl(engine, { query, limit }) {
  const searchUrl = new URL(engine.endpoint);
  searchUrl.searchParams.set("q", query);

  const browser = await chromium.launch({
    channel: engine.channel,
    chromiumSandbox: true,
    timeout: 15_000,
  });
  try {
    const page = await browser.newPage({ acceptDownloads: false });
    const finalUrl = await openSearch(page, searchUrl, engine.hosts);

    const links = page.locator(engine.links);
    const blocked = page.locator(BLOCKED_PAGE);
    const noResults = page.locator(engine.noResults).filter({ hasText: engine.noResultsText });
    try {
      await links.or(blocked).or(noResults).first().waitFor({ state: "attached", timeout: 5_000 });
    } catch (error) {
      if (!(error instanceof errors.TimeoutError)) throw error;
      throw new Error("Search result markup was not found.");
    }

    if (await blocked.count()) throw new Error("Search requires verification or consent.");
    const rows = await links.evaluateAll((anchors, { block, title, snippet }) => {
      const cleanText = (element) => (element?.textContent ?? "").replace(/\s+/g, " ").trim();
      return anchors.map((anchor) => ({
        href: anchor.getAttribute("href")?.trim(),
        title: cleanText(title ? anchor.querySelector(title) : anchor),
        snippet: cleanText(anchor.closest(block)?.querySelector(snippet)),
      }));
    }, engine);

    const results = new Map();
    for (const row of rows) {
      const url = row.href && resultUrl(row.href, finalUrl, engine.hosts);
      if (!url || !row.title || results.has(url)) continue;
      results.set(url, {
        title: row.title,
        url,
        snippet: row.snippet,
        source: engine.name,
        browser: engine.browser,
      });
      if (results.size === limit) break;
    }
    if (results.size === 0 && !(await noResults.count())) {
      throw new Error("Search returned no usable result links.");
    }
    return [...results.values()];
  } finally {
    await browser.close();
  }
}

async function openSearch(page, searchUrl, hosts) {
  let status;
  page.on("response", (response) => {
    const request = response.request();
    if (request.isNavigationRequest() && request.frame() === page.mainFrame()) {
      status = response.status();
    }
  });
  try {
    await page.goto(searchUrl.href, { waitUntil: "domcontentloaded", timeout: 15_000 });
  } catch (error) {
    if (status >= 400) throw new Error(`Search returned HTTP ${status}.`);
    if (error instanceof errors.TimeoutError) throw new Error("Search navigation timed out.");
    throw new Error(error.message.split("\n", 1)[0]);
  }
  if (status >= 400) throw new Error(`Search returned HTTP ${status}.`);

  const finalUrl = new URL(page.url());
  if (finalUrl.protocol !== "https:" || !hosts.includes(finalUrl.hostname) || finalUrl.pathname !== searchUrl.pathname) {
    throw new Error(`Search redirected to ${finalUrl.hostname}${finalUrl.pathname}.`);
  }
  return finalUrl;
}

async function main(args) {
  let options;
  try {
    options = readOptions(args);
  } catch (error) {
    console.error(`${error.message}\n\n${USAGE}`);
    process.exitCode = 2;
    return;
  }
  if (!options) {
    console.log(USAGE);
    return;
  }

  const outcomes = await Promise.allSettled(options.browsers.map((name) => crawl(engines[name], options)));
  const results = [];
  const failures = {};
  for (const [index, outcome] of outcomes.entries()) {
    if (outcome.status === "fulfilled") {
      results.push(...outcome.value);
    } else {
      failures[options.browsers[index]] = outcome.reason.message;
    }
  }

  console.log(JSON.stringify({ query: options.query, results, failures }, null, 2));
  if (outcomes.every((outcome) => outcome.status === "rejected")) process.exitCode = 1;
}

await main(process.argv.slice(2));
