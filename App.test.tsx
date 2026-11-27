import { expect, open, test } from "nsh/test";

// Only the ephemeral demo is touched, even on a machine with a real vault.
test("demo search, create, trash, restore and lock", async () => {
  const app = await open(".", { width: 1040, height: 700 });
  await app.press("体验演示库");
  await app.waitFor("Arc 工作空间");
  await app.type("搜索名称、账号、标签", "never-matches");
  await app.waitFor("没有匹配的条目");
  await app.press("新建条目");
  await app.type("条目名称", "QA Example");
  await app.type("账号或姓名", "qa@example.test");
  await app.press("密码生成器");
  await app.press("生成并填入");
  await app.press("保存条目");
  await app.waitFor("qa@example.test");
  await app.press("收藏");
  await app.press("移入回收站");
  await app.press("回收站");
  await app.waitFor("QA Example");
  await app.press("恢复条目");
  await app.waitFor("回收站为空");
  await app.press("收藏夹");
  await app.waitFor("QA Example");
  await app.press("退出演示");
  await app.waitFor("体验演示库");
  expect(app.texts()).not.toContain("QA Example");
});
