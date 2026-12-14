// A headless smoke test of the Rust root: `nsh test` builds a runner with the
// crate and drives the real UI.
import { expect, open, test } from "nsh/test";

test("shows the workspace and the request editor", async () => {
  const app = await open(".");
  const text = app.texts().join("\n");
  expect(text).toContain("RustAPI Studio");
  expect(text).toContain("获取用户列表");
  expect(text).toContain("参数名");
  expect(text).toContain("每页数量");
  expect(text).toContain("按名称搜索");
  expect(text).toContain("响应");

  // The docs preview is read-only and has no address bar/send button;
  // sending belongs to the 调试 page.
  await app.press("调试");
  expect(app.texts().join("\n")).toContain("发送");
  await app.press("编辑");
  await app.press("断言");
  expect(app.texts().join("\n")).toContain("添加断言");
  await app.press("文档");
  expect(app.texts().join("\n")).toContain("编辑接口");
});
