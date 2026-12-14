// The import menu must always show the import prompt, even if a previous
// system file panel never answered. This drives the real UI.
import { expect, open, test } from "nsh/test";

test("the import menu opens the import prompt", async () => {
  const app = await open(".");
  const screen = app.texts().join("\n");

  // The headless window is narrow, so the project tree lives in the drawer.
  try {
    await app.press("打开导航");
  } catch {
    // A wide window already shows the tree.
  }

  await app.press("添加");
  const menu = app.texts().join("\n");
  expect(menu).toContain("导入接口");
  expect(menu).toContain("粘贴 cURL / 文本");

  await app.press("导入接口 >> nth=1");
  const prompt = app.texts().join("\n");
  expect(prompt).toContain("选择要导入的接口文件");
  expect(prompt).toContain("选择文件");
  expect(prompt).toContain("粘贴 cURL / 文本");
  expect(prompt).toContain("支持 OpenAPI / Swagger");
});

// The file path fallback goes through the same parse-then-preview pipeline
// as the system file panel, and the imported document must become one
// directory per OpenAPI tag with the interfaces below it — the report was
// that 163 interfaces arrived but nothing could be expanded.
test("a document path previews and imports category directories", async () => {
  const app = await open(".");

  try {
    await app.press("打开导航");
  } catch {
    // A wide window already shows the tree.
  }

  await app.press("添加");
  await app.press("导入接口 >> nth=1");

  await app.type(
    "/Users/我/Downloads/openapi.json",
    "/Users/nbn/workspace/craftanything/apifox-craft/app/testdata/sample-163.json",
  );
  await app.press("读取并预览");

  await app.waitFor("导入预览 & 配置", { timeout: 5_000 });
  await app.wait(400);
  const preview = app.texts().join("\n");
  expect(preview).toContain("163");

  await app.press("确定导入");
  await app.waitFor("已导入 163 个接口", { timeout: 5_000 });
  await app.wait(400);

  try {
    await app.press("打开导航");
  } catch {
    // A wide window already shows the tree.
  }
  const tree = app.texts().join("\n");
  expect(tree).toContain("hermes-gateway");
  expect(tree).toContain("Responses (gateway)（9）");
  expect(tree).toContain("Sessions (gateway)（14）");
});
// Pressing the native-file button must dispatch the system request without
// blocking or closing the prompt; in the headless run the platform cancels
// it, and the prompt has to stay usable for the path fallback.
test("the file button leaves the import prompt usable", async () => {
  const app = await open(".");
  try {
    await app.press("打开导航");
  } catch {
    // A wide window already shows the tree.
  }
  await app.press("添加");
  await app.press("导入接口 >> nth=1");
  await app.press("选择文件…");
  await app.wait(300);
  expect(app.texts().join("\n")).toContain("选择要导入的接口文件");
});
