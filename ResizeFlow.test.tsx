// The directory tree pane must be resizable: its right edge is a drag band,
// and dragging it changes the pane width. While the edge is held, a small
// readout shows the width being chosen, so two drags can be compared even
// without knowing the starting width.
import { expect, open, test } from "nsh/test";

function shownWidth(app) {
  const line = app.texts().find((entry) => /^目录宽度 \d+ px$/.test(entry));
  return line ? Number(line.match(/\d+/)[0]) : null;
}

test("the directory pane widens and narrows by dragging its edge", async () => {
  const app = await open(".");
  await app.setViewport(1440, 900);
  await app.wait(300);

  await app.drag_and_hold("role:adjustable", { x: 20, y: 0 });
  await app.wait(300);
  const wider = shownWidth(app);
  expect(wider).not.toBeNull();
  await app.drop();
  await app.wait(200);
  expect(shownWidth(app)).toBeNull();

  await app.drag_and_hold("role:adjustable", { x: -100, y: 0 });
  await app.wait(300);
  const narrower = shownWidth(app);
  expect(narrower).not.toBeNull();
  expect(narrower).toBeLessThan(wider);
  await app.drop();
});
