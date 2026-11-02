import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "../src/App";

describe("OrbSearch shell", () => {
  it("opens the compact panel from the floating orb", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    expect(
      screen.getByRole("region", { name: "OrbSearch 搜索面板" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("searchbox", { name: "搜索关键词" })).toHaveFocus();
  });
});

