// The divider above the 调试 response panel must follow the pointer for the
// whole drag. It used to move one frame's worth and then stop, because every
// move rebuilt the page (and with it the drag handle), so the person saw a
// ~7 px change and the height badge never went away.
import { expect, open, test } from "nsh/test";

function shownHeight(app) {
  const line = app.texts().find((entry) => /^响应区高度 \d+ px$/.test(entry));
  return line ? Number(line.match(/\d+/)[0]) : null;
}

test("the response divider follows the pointer and resizes by the full drag", async () => {
  const app = await open(".");
  await app.setViewport(1440, 900);
  await app.wait(300);

  await app.press("调试");
  await app.wait(300);
  expect(app.texts().join("\n")).toContain("响应");

  // Up by 260 points: the response panel must grow by about that much.
  await app.drag_and_hold("label:/调整响应区高度/", { x: 0, y: -260 });
  await app.wait(200);
  const taller = shownHeight(app);
  expect(taller).not.toBeNull();
  expect(taller).toBeGreaterThan(400);
  await app.drop();
  await app.wait(200);
  // Lifting ends the drag: the badge goes away.
  expect(shownHeight(app)).toBeNull();

  // Down by 200 points: it must really shrink, not creep.
  await app.drag_and_hold("label:/调整响应区高度/", { x: 0, y: 200 });
  await app.wait(200);
  const shorter = shownHeight(app);
  expect(shorter).not.toBeNull();
  expect(shorter).toBeLessThan(taller - 150);
  await app.drop();
  await app.wait(200);
  expect(shownHeight(app)).toBeNull();
});
