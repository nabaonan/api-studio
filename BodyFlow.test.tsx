// The debug body editor must show a typed key/value form for form-data and
// x-www-form-urlencoded, and every row's type menu must offer the original's
// eight choices instead of a plain text box.
import { expect, open, test } from "nsh/test";

test("form-data and urlencoded bodies are typed key/value forms", async () => {
  const app = await open(".");

  await app.press("编辑");
  await app.press("请求体");

  const modes = app.texts().join("\n");
  for (const label of [
    "none",
    "form-data",
    "x-www-form-urlencoded",
    "JSON",
    "XML",
    "Text",
    "Binary",
    "GraphQL",
    "msgpack",
  ]) {
    expect(modes).toContain(label);
  }

  await app.press("form-data");
  let screen = app.texts().join("\n");
  expect(screen).toContain("添加参数");
  expect(screen).toContain("参数值");
  expect(screen).toContain("参数名");
  expect(screen).toContain("类型");

  // The row's type cell opens the full type list.
  await app.press("string >> nth=0");
  screen = app.texts().join("\n");
  for (const kind of [
    "string",
    "integer",
    "boolean",
    "number",
    "file",
    "array",
    "object",
    "引用模型",
  ]) {
    expect(screen).toContain(kind);
  }
  await app.press("integer");
  expect(app.texts().join("\n")).toContain("integer");

  // x-www-form-urlencoded keeps the same key/value rows.
  await app.press("x-www-form-urlencoded");
  screen = app.texts().join("\n");
  expect(screen).toContain("添加参数");
  expect(screen).toContain("编码成 a=1&b=2");
});
