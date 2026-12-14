// Importing an OpenAPI document must also create its data models and its
// response/auth components, not just the interfaces.
import { expect, open, test } from "nsh/test";

test("a document imports data models and response components", async () => {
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
    "/Users/nbn/workspace/craftanything/apifox-craft/app/testdata/openapi-models.json",
  );
  await app.press("读取并预览");
  await app.waitFor("导入预览 & 配置", { timeout: 5_000 });
  await app.wait(300);

  const preview = app.texts().join("\n");
  expect(preview).toContain("1 个数据模型、3 个组件");

  await app.press("确定导入");
  await app.waitFor("已导入 1 个接口、1 个数据模型、3 个组件", { timeout: 5_000 });
  await app.wait(400);
  const after = app.texts().join("\n");
  expect(after).toContain("1 个数据模型、3 个组件");
});
