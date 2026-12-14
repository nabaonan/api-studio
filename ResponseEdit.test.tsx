// The interface editor must let the person define the response structure and
// keep multiple named example bodies, and form-data values must change their
// editor with the row type (file / array / object).
import { expect, open, test } from "nsh/test";

test("edits the response structure and several examples", async () => {
  const app = await open(".");

  await app.press("编辑");
  await app.press("返回响应");

  let screen = app.texts().join("\n");
  expect(screen).toContain("Body 返回结构");
  expect(screen).toContain("示例数据");
  expect(screen).toContain("添加字段");
  expect(screen).toContain("+ 新建示例");

  await app.press("+ 新建示例");
  screen = app.texts().join("\n");
  expect(screen).toContain("示例 2");

  await app.press("添加字段");
  screen = app.texts().join("\n");
  expect(screen).toContain("字段名");
  expect(screen).toContain("必填");
});

test("form-data rows switch to file, array and object editors", async () => {
  const app = await open(".");

  await app.press("编辑");
  await app.press("请求体");
  await app.press("form-data");

  // The first row's type menu offers the nested types.
  await app.press("string >> nth=0");
  let screen = app.texts().join("\n");
  for (const kind of ["file", "array", "object"]) {
    expect(screen).toContain(kind);
  }

  // file: an Upload button and a path placeholder instead of a text box.
  await app.press("file");
  screen = app.texts().join("\n");
  expect(screen).toContain("Upload");
  expect(screen).toContain("选择文件");

  // array: a count plus a dynamic "添加元素" row.
  await app.press("file");
  await app.press("array");
  screen = app.texts().join("\n");
  expect(screen).toContain("个元素");
  expect(screen).toContain("添加元素");

  // object: key/value child rows and "添加字段".
  await app.press("array");
  await app.press("object");
  screen = app.texts().join("\n");
  expect(screen).toContain("个字段");
  expect(screen).toContain("添加字段");
});
