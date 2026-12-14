// Pressing 发送 while an earlier request is still in flight must send the
// request again instead of refusing with "上一个请求还在发送中".
import { expect, open, test } from "nsh/test";

test("sending again while a request is in flight is allowed", async () => {
  const app = await open(".");

  // The docs preview has no send button; switch to the debug page first.
  await app.press("调试");
  // No wait: the first send is still in flight when the second click lands.
  await app.press("发送");
  await app.press("发送");

  const after = app.texts().join("\n");
  expect(after).not.toContain("上一个请求还在发送中");
  expect(after).toContain("请求发送中");

  // The task must report back on its own: the waiting badge goes away
  // whether the real request succeeds or fails.
  await app.waitUntil(
    () => !app.texts().join("\n").includes("请求发送中"),
    { timeout: 15_000 },
  );
});

test("the interface URL shows a read-only prefix and a path", async () => {
  const app = await open(".");

  const screen = app.texts().join("\n");
  expect(screen).toContain("/users");
  expect(screen).not.toContain("{{baseUrl}}/users");

  try {
    await app.press("打开导航");
  } catch {
    // A wide window already shows the navigation rail.
  }
  await app.press("环境");
  const env = app.texts().join("\n");
  expect(env).toContain("前置 URL");
  expect(env).toContain("接口页只显示");
});

test("the debug prefix is read-only and switches environments", async () => {
  const app = await open(".");
  await app.press("调试");

  const prefix = app.texts().find((entry) => entry.startsWith("https://"));
  expect(prefix).toBeDefined();

  // The prefix is plain text, not an input: pressing it opens the picker.
  await app.press(`text:${prefix}`);
  const menu = app.texts().join("\n");
  expect(menu).toContain("切换环境前缀");
  expect(menu).toContain("预发布环境");

  await app.press("预发布环境");
  expect(app.texts().join("\n")).toContain("已切换环境前缀");
});
