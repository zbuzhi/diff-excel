# Diff Excel 界面资源

## 应用图标

两张错开的表格分别对应旧版和新版。前面的表格保留一个薄荷绿单元格，在小尺寸下也能辨认出变化。图标与窗口中的标志共用蓝绿配色。

- `diff-excel.svg` 是矢量源文件。
- `diff-excel.png` 是 1024 像素的透明底图标。
- `icon-256.png` 用于桌面窗口。
- `DiffExcel.icns` 供 macOS 应用包使用，包含 16 到 1024 像素的图标。

在装有 Xcode 命令行工具的 Mac 上运行 `sh scripts/generate-icons.sh`，可由 SVG 重建 PNG 和 ICNS。

## 试用示例

`example/before.xlsx` 和 `example/after.xlsx` 是两份虚构的采购清单。桌面版在编译时嵌入这两个文件，点击“试用示例”后在内存中读取，按 A 列订单编号对齐。示例不会写进最近使用记录。

两份表应显示 26 处差异。更新示例时，请同步检查桌面测试和[操作说明](../docs/ALIGNMENT.md)。
