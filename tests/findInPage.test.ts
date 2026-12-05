import { afterEach, describe, expect, it } from "vitest";
import { findTextRanges } from "../src/findInPage";

afterEach(() => {
  document.body.innerHTML = "";
});

describe("findTextRanges", () => {
  it("finds matching text across inline Markdown elements", () => {
    const root = document.createElement("article");
    root.innerHTML =
      "<p>Tauri <strong>desktop</strong> architecture works well.</p>";
    document.body.append(root);

    const ranges = findTextRanges(root, "desktop architecture");

    expect(ranges).toHaveLength(1);
    expect(ranges[0].toString()).toBe("desktop architecture");
  });

  it("does not match across separate block elements", () => {
    const root = document.createElement("article");
    root.innerHTML =
      "<p>First paragraph ends here.</p><p>Second paragraph starts here.</p>";
    document.body.append(root);

    expect(findTextRanges(root, "here second")).toEqual([]);
  });

  it("ignores control labels and matches case-insensitively", () => {
    const root = document.createElement("article");
    root.innerHTML =
      "<p>Provider content.</p><button>Provider button</button><p>PROVIDER again.</p>";
    document.body.append(root);

    const ranges = findTextRanges(root, "provider");

    expect(ranges).toHaveLength(2);
    expect(ranges.map((range) => range.toString())).toEqual([
      "Provider",
      "PROVIDER",
    ]);
  });
});
