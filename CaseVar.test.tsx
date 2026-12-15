// Test cases need the same {{variable}} picker as interface fields, and the
// JSON example copied into a case must be indented.
import { expect, open, test } from "nsh/test";

test("a test case can insert environment variables", async () => {
  const app = await open(".");

  await app.press("测试用例");
  await app.press("新建用例");
  let screen = app.texts().join("\n");
  expect(screen).toContain("用例名称");
  expect(screen).toContain("支持 {{变量}} 引用");

  // The first reference icon in the drawer sits on the request address.
  await app.press("读取变量 >> nth=0");
  screen = app.texts().join("\n");
  expect(screen).toContain("环境变量");
  expect(screen).toContain("全局变量");

  await app.press("text:{{baseUrl}} >> nth=0");
  expect(app.value("text:{{baseUrl}}")).toBe("{{baseUrl}}");
});
