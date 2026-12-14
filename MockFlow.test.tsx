// The Mock tab must offer a clickable address and a right-side drawer for
// adding a named expectation, matching the attached original screenshots.
import { expect, open, test } from "nsh/test";

test("the Mock URL opens and the expectation drawer saves a row", async () => {
  const app = await open(".");

  await app.press("Mock");
  const mock = app.texts().join("\n");
  expect(mock).toContain("Mock 地址");
  expect(mock).toContain("点击地址即可在新浏览器页面打开。");

  // The address itself is the link: pressing it asks the platform to open it.
  const url = app
    .texts()
    .find((entry) => entry.startsWith("http://127.0.0.1:") && entry.includes("/m1/"));
  expect(url).toBeDefined();
  await app.press(`text:${url}`);
  expect(app.openedUrls()).toContain(url);

  // A name is required: saving an empty form keeps the drawer open and
  // explains what is missing instead of silently dropping the expectation.
  await app.press("+ 新建期望");
  expect(app.texts().join("\n")).toContain("参数条件");
  await app.press("保存");
  expect(app.texts().join("\n")).toContain("请填写期望名称");

  await app.type("例如 limit", "limit");
  expect(app.value("text:limit")).toBe("limit");
  await app.type("期望匹配的值", "10");
  expect(app.value("text:10")).toBe("10");
  await app.type("给这个期望起个名字", "limit 等于 10");
  expect(app.value("text:limit 等于 10")).toBe("limit 等于 10");
  await app.press("保存");

  const saved = app.texts().join("\n");
  expect(saved).toContain("limit 等于 10");
  expect(saved).not.toContain("参数条件");

  // Clicking the saved row opens the same drawer in edit mode, with the
  // condition and body that were just entered.
  await app.press("limit 等于 10");
  const editing = app.texts().join("\n");
  expect(editing).toContain("编辑期望");
  expect(editing).toContain("删除期望");
  expect(app.value("text:limit")).toBe("limit");
  expect(app.value("text:10")).toBe("10");
});
