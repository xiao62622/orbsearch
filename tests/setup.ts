import "@testing-library/jest-dom/vitest";

class TestPointerEvent extends MouseEvent {
  readonly pointerId: number;

  constructor(type: string, params: PointerEventInit = {}) {
    super(type, params);
    this.pointerId = params.pointerId ?? 0;
  }
}

Object.defineProperty(window, "PointerEvent", {
  configurable: true,
  value: TestPointerEvent,
  writable: true,
});

