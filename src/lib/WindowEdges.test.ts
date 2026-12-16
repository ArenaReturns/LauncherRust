import { expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import WindowEdges from "./WindowEdges.svelte";

it("délègue les quatre bords et les quatre coins au système et ignore le clic droit", async () => {
  const controls = {
    isMaximized: vi.fn().mockResolvedValue(false),
    startResizeDragging: vi.fn().mockResolvedValue(undefined)
  };
  const app = mount(WindowEdges, { target: document.body, props: { controls, onerror: vi.fn() } });
  try {
    flushSync();
    for (const direction of [
      "North",
      "South",
      "West",
      "East",
      "NorthEast",
      "NorthWest",
      "SouthEast",
      "SouthWest"
    ]) {
      const area = document.querySelector(".edges ." + direction)!;
      for (const button of [2, 0])
        area.dispatchEvent(new MouseEvent("mousedown", { button, bubbles: true }));
      expect(controls.startResizeDragging).toHaveBeenLastCalledWith(direction);
    }
    expect(controls.startResizeDragging).toHaveBeenCalledTimes(8);
    controls.isMaximized.mockResolvedValue(true);
    window.dispatchEvent(new Event("resize"));
    await vi.waitFor(() => expect(document.querySelector(".edges")).toBeNull());
    controls.isMaximized.mockResolvedValue(false);
    window.dispatchEvent(new Event("resize"));
    await vi.waitFor(() => expect(document.querySelector(".edges")).not.toBeNull());
  } finally {
    await unmount(app);
  }
});
