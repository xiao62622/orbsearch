import ReactMarkdown from "react-markdown";
import { openOriginal } from "../api";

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
  markdown: string;
}

export function MarkdownReader({ markdown }: MarkdownReaderProps) {
  return (
    <ReactMarkdown
      allowedElements={ALLOWED_ELEMENTS}
      components={{
        a({ href, children }) {
          const isSafe = /^https?:\/\//i.test(href ?? "");
          return (
            <a
              href={isSafe ? href : undefined}
              rel="noreferrer"
              onClick={(event) => {
                event.preventDefault();
                if (isSafe && href) {
                  void openOriginal(href);
                }
              }}
            >
              {children}
            </a>
          );
        },
      }}
      skipHtml
    >
      {markdown}
    </ReactMarkdown>
  );
}
