// Closing the 通用 popup must return to 设置, not dismiss the settings window
// as well, so the person can keep switching themes and other preferences.
import { expect, open, test } from "nsh/test";

test("closing 通用 returns to 设置 and leaves the appearance controls usable", async () => {
  const app = await open(".");

  await app.press("设置");
  expect(app.texts().join("\n")).toContain("背景、主色、字体大小与界面风格");

  await app.press("通用");
  expect(app.texts().join("\n")).toContain("当前外观、请求与本地数据");

  // Only the 通用 popup closes. The 设置 window underneath is still there,
  // with its 外观 pane ready to use.
  await app.press("关闭通用");
  let screen = app.texts().join("\n");
  expect(screen).not.toContain("当前外观、请求与本地数据");
  expect(screen).toContain("背景、主色、字体大小与界面风格");

  // The appearance controls still respond after closing the popup.
  await app.press("深色");
  screen = app.texts().join("\n");
  expect(screen).toContain("背景、主色、字体大小与界面风格");

  await app.press("完成");
  expect(app.texts().join("\n")).not.toContain("背景、主色、字体大小与界面风格");
});

// 完成 is the popup's own action: it dismisses the popup and leaves the 设置
// window open, exactly like the X. Only 外观 is the settings window itself.
test("完成 in 通用 closes the popup and keeps 设置 open", async () => {
  const app = await open(".");

  await app.press("设置");
  await app.press("通用");
  expect(app.texts().join("\n")).toContain("当前外观、请求与本地数据");

  await app.press("完成通用设置");
  const screen = app.texts().join("\n");
  expect(screen).not.toContain("当前外观、请求与本地数据");
  expect(screen).toContain("背景、主色、字体大小与界面风格");

  await app.press("关于");
  expect(app.texts().join("\n")).toContain("Native Shell (NSH) + Rust");
  await app.press("完成关于设置");
  const back = app.texts().join("\n");
  expect(back).not.toContain("Native Shell (NSH) + Rust");
  expect(back).toContain("背景、主色、字体大小与界面风格");
});
