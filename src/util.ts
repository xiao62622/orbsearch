export function toUserMessage(reason: unknown): string {
  const message = String(reason ?? "");
  const normalized = message.toLowerCase();

  if (normalized.includes("configure a search api")) {
    return "请先在设置中配置搜索 API。";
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
  if (normalized.includes("timed out") || normalized.includes("timeout")) {
    return "请求超时，请稍后重试。";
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
