import { LoaderCircle } from "lucide-react";
import { createContext, useContext } from "react";
import ReactMarkdown, { type Components } from "react-markdown";

const ALLOWED_ELEMENTS = [
  "p",
  "br",
  "strong",
  "em",
  "del",
  "blockquote",
  "code",
  "pre",
  "ul",
  "ol",
  "li",
  "h1",
  "h2",
  "h3",
  "h4",
  "hr",
  "a",
];

interface MarkdownReaderProps {
  baseUrl: string;
  markdown: string;
  isOpeningPage?: (url: string) => boolean;
  onOpenOriginal: (url: string) => Promise<void>;
}

type LinkActions = Omit<MarkdownReaderProps, "markdown">;
const LinkContext = createContext<LinkActions | null>(null);

function resolveLink(href: string | undefined, baseUrl: string): string | null {
  if (!href || href.startsWith("#")) {
    return null;
  }
  try {
    const url = new URL(href, baseUrl);
    return ["http:", "https:"].includes(url.protocol) ? url.toString() : null;
  } catch {
    return null;
  }
}

const components: Components = {
  a: function ArticleLink({ href, children }) {
    const actions = useContext(LinkContext)!;
    const url = resolveLink(href, actions.baseUrl);
    const opening = !!url && !!actions.isOpeningPage?.(url);
    return (
      <a
        href={url ?? undefined}
        rel="noreferrer"
        aria-busy={opening || undefined}
        aria-disabled={opening || undefined}
        onClick={(event) => {
          event.preventDefault();
          if (url && !opening) void actions.onOpenOriginal(url);
        }}
      >
        {children}
        {opening && <LoaderCircle aria-hidden="true" className="spin" size={13} />}
      </a>
    );
  },
};

export function MarkdownReader({ markdown, ...actions }: MarkdownReaderProps) {
  return (
    <LinkContext.Provider value={actions}>
      <ReactMarkdown allowedElements={ALLOWED_ELEMENTS} components={components} skipHtml>
        {markdown}
      </ReactMarkdown>
    </LinkContext.Provider>
  );
}
