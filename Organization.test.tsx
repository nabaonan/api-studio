// The original starts above the interface tree: a team owns projects, and
// each project owns the modules and interfaces. This drives that hierarchy.
import { expect, open, test } from "nsh/test";

test("teams own projects and switching projects keeps their interfaces", async () => {
  const app = await open(".");

  // The sidebar's project switcher opens the team/project home. A headless
  // engine starts in the narrow layout, so open the navigation drawer first.
  await app.press("打开导航");
  await app.press("示例项目");

  const home = app.texts().join("\n");
  expect(home).toContain("我的团队");
  expect(home).toContain("新建项目");
  expect(home).toContain("开放平台");
  expect(home).toContain("移动端 BFF");

  // Creating a project from the home card opens a ready workspace.
  await app.press("text:在「我的团队」下创建");
  expect(app.texts().join("\n")).toContain("创建并进入");
  await app.press("创建并进入");
  expect(app.texts().join("\n")).toContain("新接口");
  await app.press("打开导航");
  await app.press("新项目");

  // Another team shows its own project list.
  await app.press("团队：增长团队");
  expect(app.texts().join("\n")).toContain("会员中心");

  // Opening a project returns to the interface workspace with that
  // project's own module and starter interface.
  await app.press("项目：会员中心");
  const project = app.texts().join("\n");
  expect(project).toContain("默认模块");
  expect(project).toContain("新接口");

  // Back home, the active project is marked and can be left again.
  await app.press("打开导航");
  await app.press("会员中心");
  expect(app.texts().join("\n")).toContain("当前");

  // A team can be created from the team rail; it starts empty and is
  // immediately selected on the home page.
  await app.press("新建团队");
  expect(app.texts().join("\n")).toContain("创建团队");
  await app.press("创建团队");
  const created = app.texts().join("\n");
  expect(created).toContain("新团队");
  expect(created).toContain("0 个项目");
});
