import { expect, open, test } from "nsh/test";

// Only the ephemeral demo is touched, even on a machine with a real vault.
test('recent contains explicit selections, not the automatic first result', async () => {
  const app = await open('.', { width: 1040, height: 740 });
  await app.press('体验演示库');
  await app.press('id:entry-list >> text:Git 仓库');
  await app.press('最近使用');
  await app.waitFor('Git 仓库');
  expect(app.texts()).not.toContain('Arc 工作空间');
});
test("create and edit keep both columns and preserve search on cancel/save", async () => {
  const app = await open(".", { width: 890, height: 740 });
  await app.press("体验演示库");
  await app.press("收藏夹");
  await app.type("搜索名称、账号、标签", "Arc");
  await app.press("新建条目");
  await app.type("条目名称", "Temporary draft");
  expect(app.texts()).toContain("回收站");
  expect(app.texts()).toContain("Arc 工作空间");
  expect(app.value("搜索名称、账号、标签")).toBe("Arc");
  await app.keyboard.press("escape");
  await app.waitFor("复制验证码");
  for (const field of ["用户名", "密码", "网站", "验证码", "备注", "标签"]) {
    expect(app.count(`label:复制${field}`)).toBe(1);
  }
  expect(app.enabled("label:编辑")).toBe(true);
  await app.press("label:编辑");
  expect(app.enabled("label:编辑")).toBe(false);
  expect(app.value("条目名称")).toBe("Arc 工作空间");
  await app.press("保存条目");
  await app.waitFor("条目已保存。");
  expect(app.value("搜索名称、账号、标签")).toBe("Arc");
});

test("new categories create and filter records in the narrow inspector", async () => {
  const app=await open(".",{width:890,height:570});
  await app.press("体验演示库");
  const headings = app.texts().filter(t => ["分类", "标签", "审计", "其他"].includes(t));
  expect(headings.slice(0, 4)).toEqual(["分类", "标签", "审计", "其他"]);
  const retired = ["无线网络", "软件许可", "银行账户"];
  for (const type of retired) expect(app.texts()).not.toContain(type);
  await app.press("银行卡");
  await app.press("label:新建条目");
  await app.waitFor("持卡人");
  for (const type of retired) expect(app.texts()).not.toContain(type);
  await app.type("条目名称","Card QA");
  await app.type("账号或姓名","QA Holder");
  await app.press("保存条目");
  await app.waitFor("QA Holder");
  await app.press("身份证件");
  expect(app.texts()).not.toContain("Card QA");
});

test('SSH helpers appear only on an active server', async()=>{
  const app=await open('.', {width:1040,height:740});await app.press('体验演示库');
  await app.press('服务器');await app.press('label:新建条目');
  await app.type('条目名称','SSH fixture');await app.type('账号或姓名','qa');await app.type('主机地址','dev.example:2222');await app.press('保存条目');
  await app.waitFor('ssh -p 2222 -l qa -- dev.example');await app.waitFor('复制 SSH 命令');
  for (const keyAction of ['复制 Agent 登录公钥','另存公钥（.pub）','导出加密私钥','复制 SSH 公钥']) {
    expect(app.texts()).not.toContain(keyAction);
  }
  await app.rightClick('id:entry-list >> text:SSH fixture');await app.chooseMenuItem('归档');await app.press('已归档');await app.waitFor('已归档 · 请先恢复再使用');
  expect(app.texts()).not.toContain('复制 SSH 命令');expect(app.texts()).not.toContain('导入 Ed25519 公钥');
});

test("right-click actions target the clicked record and preserve its fields", async () => {
  const app = await open(".",{width:1040,height:740});
  await app.press("体验演示库");
  // Git is not the initially selected record.
  const choose = async (row:string, action:string) => {
    await app.rightClick(`id:entry-list >> text:${row}`);
    expect((app.menu() || []).map(m=>m.label)).toContain(action);
    await app.chooseMenuItem(action);
  };
  await choose("Git 仓库", "编辑");
  expect(app.value("条目名称")).toBe("Git 仓库");
  await app.press("放弃修改");
  await choose("Git 仓库", "创建副本");
  const copy = "Git 仓库 (副本)";
  await app.waitFor(copy);
  await choose(copy,"取消收藏");
  await choose(copy,"收藏");
  await app.press("收藏夹");
  await choose(copy,"添加标签");
  await app.type("查找已有标签","工作");
  await app.press("id:tag-options >> text:工作");
  await app.type("例如：工作, 个人", "MenuQA");
  await app.press("保存条目");
  await app.press("label:标签：MenuQA");
  await choose(copy,"更改分类 > 安全笔记");
  expect(app.texts()).toContain("密码");
  await choose(copy,"归档");
  await app.waitFor("此标签还没有条目");
  await app.press("已归档");
  await app.waitFor("已归档 · 请先恢复再使用");
  expect(app.count("label:复制密码")).toBe(0);
  expect(app.enabled("label:编辑")).toBe(false);
  await choose(copy,"取消归档");
  await app.press("全部条目");
  await choose(copy,"移入回收站");
  await app.press("回收站");
  await choose(copy,"恢复条目");
  await app.press("全部条目");
  await app.waitFor(copy);
  await app.press(`id:entry-list >> text:${copy}`);
  await app.keyboard.press("mod+e");
  await app.waitFor("条目名称"); // The native menu dispatches on the next event-loop turn.
  expect(app.value("条目名称")).toBe(copy);
  await app.rightClick("id:entry-list >> text:Git 仓库");
  expect((app.menu() || []).every(m=>m.disabled)).toBe(true);
  await app.closeMenu();
  await app.press("放弃修改");
}, 90000); // Allow the full sequence of native menu interactions on CI.

test("tag filters, empty labels, inherited tags and Escape return", async () => {
  const app = await open(".", {width: 1040, height: 700});
  await app.press("体验演示库");
  await app.press("label:标签：工作");
  await app.waitFor("工作室 Wi-Fi");
  expect(app.texts()).toContain("Arc 工作空间");
  expect(app.texts()).not.toContain("Git 仓库");
  await app.press("label:新建标签");
  await app.type("输入标签名称", "Personal QA");
  await app.press("创建标签");
  await app.waitFor("此标签还没有条目");
  await app.press("新建条目");
  expect(app.value("例如：工作, 个人")).toBe("Personal QA");
  await app.type("条目名称", "Tagged example");
  await app.press("保存条目");
  await app.waitFor("条目已保存。");
  expect(app.texts()).not.toContain("Arc 工作空间");
  await app.press("保管库设置");
  await app.keyboard.press("escape");
  await app.waitFor("Tagged example");
});

test('inspector steps through the filtered index and masks the next record', async()=>{
  const app=await open('.', {width:890,height:700});await app.press('体验演示库');
  await app.press('收藏夹');await app.type('搜索名称、账号、标签','example.test');
  await app.press('label:显示');await app.waitFor('demo-only-short');
  await app.press('label:下一条');await app.waitFor('lin@example.test');
  expect(app.count('label:隐藏')).toBe(0);expect(app.enabled('label:下一条')).toBe(false);
  expect(app.value('搜索名称、账号、标签')).toBe('example.test');
  await app.press('label:上一条');expect(app.enabled('label:上一条')).toBe(false);
  expect(app.count('label:显示')).toBe(1);
});

test("quick access is a separate dismissible window", async()=>{
  const app=await open(".",{width:1040,height:740});expect(app.window("upass-quick").state()).toBeNull();
  await app.press("体验演示库");const quick=app.texts().find(t=>t.startsWith("快速取用"));expect(!!quick).toBe(true);
  await app.press(quick!);expect(app.window("upass-quick").state()).not.toBeNull();
  await app.keyboard.press('g');await app.keyboard.press('i');await app.keyboard.press('t');
  expect(app.value('快速搜索条目')).toBe('git');
  await app.waitFor('Git 仓库    lin@example.test');
  expect(app.texts()).not.toContain('Arc 工作空间    studio@example.test');
  await app.keyboard.press('enter');await app.waitFor('条目操作');
  await app.keyboard.press('z');await app.waitFor('没有匹配的操作');
  await app.keyboard.press('escape');await app.waitFor('Git 仓库    lin@example.test');
  expect(app.value('快速搜索条目')).toBe('git');
  await app.keyboard.press('z');
  await app.waitFor('没有匹配的条目');
  for(let i=0;i<4;i++) await app.keyboard.press('backspace');
  await app.waitFor('Arc 工作空间    studio@example.test');
  expect(app.value('搜索名称、账号、标签')).toBe('');
  await app.window("upass-quick").pressClose();expect(app.window("upass-quick").state()).toBeNull();await app.waitFor("Arc 工作空间");
});

test("tag management, audit chips and guarded sharing", async()=>{
  const app=await open(".",{width:1040,height:740});await app.press("体验演示库");
  await app.rightClick("label:标签：工作");await app.chooseMenuItem("重命名标签");await app.type("目标标签名称","Projects");await app.press("确认");
  await app.rightClick("label:标签：Projects");await app.chooseMenuItem("合并标签");await app.type("目标标签名称","开发");await app.press("确认");
  await app.rightClick("label:标签：开发");await app.chooseMenuItem("删除标签");await app.waitFor("仅移除标签，不删除条目。");await app.press("确认");
  await app.press("密码检查");await app.press("缺失");await app.press("弱密码");await app.press("重复");await app.press("全部条目");
  await app.rightClick("id:entry-list >> text:Git 仓库");await app.chooseMenuItem("加密分享");await app.waitFor("重复分享口令");await app.press("取消");await app.waitFor("添加附件");
});

test("demo search, create, trash, restore and lock", async () => {
  const app = await open(".", { width: 1040, height: 700 });
  await app.press("体验演示库");
  await app.waitFor("Arc 工作空间");
  await app.type("搜索名称、账号、标签", "never-matches");
  await app.waitFor("没有匹配的条目");
  expect(app.enabled("label:编辑")).toBe(false);
  await app.press("label:新建条目");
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
  expect(app.enabled("label:编辑")).toBe(false);
  expect(app.count("label:复制密码")).toBe(0);
  await app.press("恢复条目");
  await app.waitFor("回收站为空");
  await app.press("收藏夹");
  await app.waitFor("QA Example");
  await app.press("退出演示");
  await app.waitFor("体验演示库");
  expect(app.texts()).not.toContain("QA Example");
});
