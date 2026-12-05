import type { SearchRegion } from "./types";

export function toUserMessage(reason: unknown): string {
  const message = String(reason ?? "");
  const normalized = message.toLowerCase();

  if (normalized.includes("configure a search api")) {
    return "请先在设置中配置搜索 API。";
  }
  if (
    normalized.includes("built-in web search") ||
    normalized.includes("public results")
  ) {
    return "内置搜索暂时没有返回可用网页。";
  }
  if (normalized.includes("configure a summary api")) {
    return "请先在设置中配置摘要 API 和模型。";
  }
  if (normalized.includes("authentication") || normalized.includes("denies")) {
    return "该页面需要登录或不允许公开访问。";
  }
  if (normalized.includes("payment")) {
    return "该页面需要付费，OrbSearch 不会绕过付费墙。";
  }
  if (normalized.includes("rate limit")) {
    return "页面暂时限制了公开访问，请稍后重试。";
  }
  if (normalized.includes("javascript")) {
    return "该页面由脚本动态渲染，只能读取静态正文。可以点「打开原网页」查看。";
  }
  if (
    normalized.includes("did not contain readable content") ||
    normalized.includes("not enough readable text") ||
    normalized.includes("empty document")
  ) {
    return "这个页面没有可直接读取的正文。可以点「打开原网页」查看。";
  }
  if (normalized.includes("not a readable html or text")) {
    return "该链接不是网页正文，可能是 PDF、图片或下载文件。";
  }
  if (normalized.includes("redirect")) {
    return "页面重定向次数过多，无法读取。";
  }
  if (normalized.includes("timed out") || normalized.includes("timeout")) {
    return "请求超时，该站点响应太慢或拒绝连接。可以点「打开原网页」查看。";
  }
  if (normalized.includes("could not connect")) {
    return "无法连接到该站点，可能被站点或网络拦截。可以点「打开原网页」查看。";
  }
  if (normalized.includes("network request failed")) {
    return "网络请求失败，请检查网络后重试。";
  }
  if (
    normalized.includes("host lookup") ||
    normalized.includes("did not resolve")
  ) {
    return "域名解析失败，该站点可能已下线。";
  }
  if (
    normalized.includes("public host") ||
    normalized.includes("non-public") ||
    normalized.includes("local network") ||
    normalized.includes("only http")
  ) {
    return "该地址不是可安全访问的公开网页。";
  }
  if (normalized.includes("size limit")) {
    return "页面内容超过大小限制。";
  }
  if (normalized.includes("secret")) {
    return "系统凭据库操作失败。";
  }
  if (normalized.includes("database")) {
    return "本地数据操作失败。";
  }
  if (normalized.includes("invalid json") || normalized.includes("http status")) {
    return "Provider 返回了无法识别的响应。";
  }

  return "操作未完成，请稍后重试。";
}

export function fileNameForTitle(title: string): string {
  const normalized = title
    .normalize("NFKC")
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 80);
  return normalized || "OrbSearch article";
}

export function hostForUrl(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}
export function searchRegionForUrl(url: string): SearchRegion {
  let host = "";
  try {
    host = new URL(url).hostname.toLowerCase().replace(/\.$/, "");
  } catch {
    return "international";
  }

  const domesticHosts = [
    "baidu.com",
    "bilibili.com",
    "csdn.net",
    "douban.com",
    "huawei.com",
    "jd.com",
    "sina.com",
    "sohu.com",
    "taobao.com",
    "tencent.com",
    "weibo.com",
    "xiaohongshu.com",
    "zhihu.com",
  ];
  return host.endsWith(".cn") ||
    host.endsWith(".中国") ||
    host.endsWith(".公司") ||
    host.endsWith(".网络") ||
    domesticHosts.some(
      (suffix) => host === suffix || host.endsWith(`.${suffix}`),
    )
    ? "domestic"
    : "international";
}
