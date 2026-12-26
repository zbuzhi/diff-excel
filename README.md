<p align="center">
  <img src="assets/icon-256.png" width="96" alt="Diff Excel 图标">
</p>

<h1 align="center">Diff Excel</h1>
<p align="center">把两个版本的 Excel 放进来，看看哪里变了。</p>
<p align="center">
  <a href="https://github.com/zbuzhi/diff-excel/releases/latest">下载最新版</a> ·
  <a href="https://github.com/zbuzhi/diff-excel/issues">反馈问题</a> ·
  <a href="#在-git-中使用">Git difftool</a>
</p>

Diff Excel 在本机对比两份 `.xlsx`，列出新增、删除和修改。点开一处差异就能核对新旧值、数据类型和公式。需要留档时，再导出带高亮的 Excel 和完整日志。

表格重新排过序或中间插了行？选择 **按主键对齐**，点一下「订单编号」之类的唯一标识。下图中的订单从第 2 行移到第 3 行，采购数量从 1500 增至 1800，详情显示 `D2 → D3` 和 `+300 (+20%)`。

<img src="docs/screenshots/alignment.png" width="900" alt="订单移位后按编号查看采购数量、新旧坐标和变化幅度">

> **v2.2.0** 新增主键对齐、整行对照和深色模式。点首页「试用示例」即可体验，也可以[下载两份采购清单和示例报告](https://github.com/zbuzhi/diff-excel/releases/download/v2.2.0/DiffExcel-demo.zip)。

## 下载

| 系统 | 下载 | 说明 |
| --- | --- | --- |
| Windows x64 | [下载 ZIP](https://github.com/zbuzhi/diff-excel/releases/latest/download/DiffExcel-windows-x64.zip) | 解压后运行 `DiffExcel.exe`；包内也有命令行版本 |
| macOS Apple Silicon | [下载 DMG](https://github.com/zbuzhi/diff-excel/releases/latest/download/DiffExcel-macos-apple-silicon.dmg) | 适用于 M 系列芯片的 Mac |
| macOS Intel | [下载 DMG](https://github.com/zbuzhi/diff-excel/releases/latest/download/DiffExcel-macos-intel.dmg) | 适用于 Intel 芯片的 Mac |

不确定 Mac 的芯片型号，可以在苹果菜单的“关于本机”里查看。打开 DMG 后，把 **Diff Excel** 拖进 **Applications** 即可。

目前 Mac 安装包没有 Apple 开发者签名和公证。第一次打开可能需要到“系统设置 → 隐私与安全性”中允许打开。Windows 安装包也没有代码签名。

[所有版本与更新记录](https://github.com/zbuzhi/diff-excel/releases)。Linux 暂不提供安装包，可以从源码构建。

## 怎么用

第一次打开时，点 **试用示例**，就能用两份虚构的采购清单走完对比、搜索和导出。示例不会加入最近使用记录。

<img src="docs/screenshots/welcome.png" width="820" alt="同时选择两份 Excel，也能拖入对应版本或直接试用示例">

1. **选文件**。同时拖入两份文件，或分别选择旧版和新版。顺序反了就点中间的交换按钮。同名文件会显示来源目录。
2. **确定对应关系**。默认按坐标对比。若行顺序变了，切换到「按主键对齐」并点选表头。同名工作表会自动配对，改过名的工作表可以在「工作表配对」中手动指定。
3. **核对差异**。点「开始对比」。宽窗口会自动显示首条详情。按上下键切换，长备注可展开全文，复制按钮始终复制整个单元格。拖动「旧内容」和「新内容」表头之间的竖线调整列宽，双击平分。
4. **查看上下文**。双击列表行或按空格打开「整行对照」。即使订单移到了别处，也能并排查看匹配到的两行，包括未变的字段。
5. **查找或筛选**。搜索编号、字段、旧坐标、新坐标或内容。顶部分类计数会随搜索词和工作表更新。点击计数筛选类型，清除所有筛选后回到之前浏览的位置。
6. **按需导出**。点「导出报告」生成本次比较的**全部差异**。正在筛选时按钮显示「导出完整报告」。完成后可以打开报告或所在文件夹。

点左上角返回，再点「查看上次结果」可接着核对。换文件、调整配对或改对比方式后，旧结果会有提示。重新比较失败或取消时仍能回看上次成功的结果。

「偏好设置」可切换跟随系统、浅色或深色外观，设置输出目录、高亮颜色、格式和批注。导出选项随时可改，无需重新比较。「最近使用」能一次重新载入上次对比的两份文件，也可清空记录，原文件会保留。

| 快捷键 | 操作 |
| --- | --- |
| `Cmd/Ctrl + O` | 在首页选择文件 |
| `Cmd/Ctrl + Enter` | 开始对比 |
| `Cmd/Ctrl + F` | 在结果页搜索，已有关键词会自动选中 |
| 搜索框中按 `Enter` | 打开第一条匹配结果 |
| `↑` / `↓` | 浏览上一处或下一处差异，支持跨页 |
| `空格` | 对照所选单元格所在的整行 |
| `Page Up` / `Page Down` | 上一页或下一页 |
| `Home` / `End` | 首页或末页，也可点击页码直接输入 |
| `Cmd/Ctrl + E` | 导出完整报告 |
| `Cmd/Ctrl + ,` | 偏好设置 |
| `Cmd/Ctrl + /` | 查看快捷键 |
| `Esc` | 关闭弹窗、退出搜索或关闭详情 |

### 怎样选主键

- 有唯一订单号就点“订单号”。一张订单包含多个明细时，可以再选“行号”或“物料编码”，也能直接填 `A,C`。两份表应使用相同的列位置。
- “表头行数”默认是 1。多行表头填实际行数，无表头填 0。表头仍按坐标比较，最后一行表头用作字段名。
- 默认对所有已选且新旧两侧都有的工作表使用同一组主键。各表结构不同时，在“应用于”选择一张新表，其余工作表按坐标比较。
- 每个非空数据行都要有完整编号，组合后的编号必须唯一。空值、重复、公式或错误值会提示工作表和行号。全空行和只有样式的行会跳过。
- 编号按原始值转成的文字匹配，保留大小写、空格和文本前导零。数值 `12` 和文本 `12` 会配到同一行，类型变化单独列出。文本 `0012` 是另一个编号。改编号会计作删除旧行并新增一行。
- 匹配行只移动位置时不计差异。顶部行数统计与下方单元格计数分开，例如新增一行有 7 个非空格，会列出 7 处新增。

[查看主键对齐的实际界面与性能验证](docs/ALIGNMENT.md)

<details>
<summary>查看深色模式和整行对照</summary>

<img src="docs/screenshots/dark.png" width="820" alt="深色模式下突出显示备注中变动的文字">

<img src="docs/screenshots/row-preview.png" width="820" alt="旧表第 2 行和新表第 3 行并排显示，采购数量和备注有所变化">

</details>

[查看 v2.1.0 的历史操作演示](https://raw.githubusercontent.com/zbuzhi/diff-excel/v2.1.0/docs/screenshots/demo.gif)

## 导出的文件在哪里

默认保存到系统文档目录下的 `Diff Excel` 文件夹。可在「偏好设置」中更改位置。每次导出都会新建一个独立目录，包含以下两个文件。

- **`diff.xlsx`** 以新版本为基础，高亮变化的单元格。开启批注后还能看到旧内容。
- **`changes.txt`** 记录每处差异的工作表、单元格位置和前后内容。

按主键对齐时，高亮落在记录的新位置。整行删除会将旧记录放在单独的“已删行-…”工作表中，原位置即使已有其他订单也不会被覆盖。删除页上的旧公式按文本保存，避免换位置后重新计算。

原来的两个文件不会被修改，之前生成的报告也不会被覆盖。

## 使用前了解这几件事

- 目前支持 `.xlsx`，不支持旧的 `.xls` 和加密工作簿。
- 默认按单元格坐标比较。主键模式只对齐行，列仍按列字母对应。
- 比较单元格的值、数据类型和公式，不把单纯的颜色、字体等样式调整算作内容变化。
- 不重新计算或改写公式。公式文本或文件内保存的计算结果变化都会计入差异，包括移动行后公式引用地址发生变化的情况。
- 数值变化按原始数值计算，旧值大于零时同时显示变化百分比。详情中的数值提示会做显示舍入，不改变比较和导出内容。
- 搜索和筛选覆盖全部差异，列表按每页 **200 条**加载。差异和搜索索引会占用本机临时磁盘空间，正常关闭或替换结果时释放。只有点击导出才会生成 Excel 和完整日志。
- 处理时可以请求取消；读取文件或保存 Excel 时，需要等当前阶段结束后清理，不会强行中断文件写入。
- 保留格式时，以新工作簿为基础保留其他工作表和跨表引用；删除的工作表会另建报告页。复杂图表、透视表、外部链接等仍建议用自己的文件确认效果。


## 在 Git 中使用

如果 Excel 文件也放在 Git 里，可以把 Diff Excel 配成外部 diff 工具。Git 传入旧、新文件后，软件会自动加载它们。

macOS，假设已经安装到 Applications：

```sh
git config --global diff.tool diffexcel
git config --global difftool.diffexcel.cmd '"/Applications/Diff Excel.app/Contents/MacOS/diff-excel" "$LOCAL" "$REMOTE"'
git config --global difftool.prompt false

git difftool HEAD~1 HEAD -- '*.xlsx'
```

Windows，在 Git Bash 中配置，路径换成自己的安装位置：

```sh
git config --global diff.tool diffexcel
git config --global difftool.diffexcel.cmd '"C:/Tools/DiffExcel.exe" "$LOCAL" "$REMOTE"'
git config --global difftool.prompt false
```

也可以在图形 Git 客户端中设置外部比较工具，分别传入旧文件、新文件路径。命令需等待窗口关闭后再退出，方便 Git 清理临时文件。新增或删除文件的一侧支持 `/dev/null`、Windows `NUL` 和零字节占位文件。

## 命令行

不需要打开窗口时，可以直接生成报告：

```sh
diff-excel --headless "old.xlsx" "new.xlsx" --output ./reports

# 只对“采购明细”表使用 A、C 两列组合匹配，前两行是表头
diff-excel --headless "old.xlsx" "new.xlsx" --key A,C --header-rows 2 --key-sheet "采购明细" --output ./reports
```

`--key A` 指定单列主键，省略时按坐标比较。`--header-rows` 和 `--key-sheet` 需要与 `--key` 一起使用。不加 `--headless` 时，这些选项也能预填到桌面窗口。

Windows ZIP 包中的独立命令行程序是 `diff-excel-cli.exe`：

```powershell
.\diff-excel-cli.exe --headless "old.xlsx" "new.xlsx" --output "C:\Reports"
```

可加 `--no-format` 不保留单元格格式，`--no-comments` 不添加旧内容批注，或用 `--color '#DCEBFF'` 指定高亮色。Windows 桌面版如果遇到显卡驱动问题，可尝试 `--software`；命令行版本不会初始化图形界面。

## 从源码运行

需要 Rust 1.89 或更高版本。克隆仓库后：

```sh
cargo run --locked

# 启动时加载两个文件
cargo run --locked -- "旧版本.xlsx" "新版本.xlsx"

# 仅构建命令行版本
cargo build --release --locked --no-default-features
```

Linux 桌面构建还需要系统库，例如 Ubuntu：

```sh
sudo apt-get install libgtk-3-dev libxkbcommon-dev libwayland-dev \
  libx11-dev libxrandr-dev libxi-dev libxcursor-dev libgl1-mesa-dev
```

本地检查：

```sh
cargo fmt --all -- --check
cargo test --locked --all-targets
cargo test --locked --no-default-features
cargo clippy --locked --all-targets -- -D warnings
```

推送与 Cargo 版本一致的 `v*` 标签后，GitHub Actions 会运行检查，构建 Windows 和两种架构的 Mac 安装包，生成示例报告，再上传到对应 Release。每个版本同时提供 `SHA256SUMS.txt` 校验文件。

## 反馈

遇到问题可以[提一个 Issue](https://github.com/zbuzhi/diff-excel/issues)。请尽量说明系统版本、操作步骤、预期结果和实际结果。如果方便，附一份去掉敏感数据的最小样本，会更容易复现。

## 许可证

[MIT](LICENSE)。Excel 读写基于 [umya-spreadsheet](https://github.com/MathNya/umya-spreadsheet)，桌面界面基于 [egui / eframe](https://github.com/emilk/egui)。
