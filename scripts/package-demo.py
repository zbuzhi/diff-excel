"""Run the release binary on the in-app example and package the inputs and report."""
import subprocess
import sys
import tempfile
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[1]
SAMPLE = ROOT / "assets" / "example"
DEST = ROOT / "dist" / "DiffExcel-demo.zip"


def package(binary):
    with tempfile.TemporaryDirectory() as work:
        result = subprocess.run(
            [binary, "--headless", SAMPLE / "before.xlsx", SAMPLE / "after.xlsx",
             "--key", "A", "--color", "#DCEBFF", "--output", work],
            check=True, stdout=subprocess.PIPE, encoding="utf-8",
        )
        count, excel, log = result.stdout.splitlines()
        changes = Path(log).read_text(encoding="utf-8")
        if count != "26 differences" or "总差异：26，新增：8，删除：7，修改：11" not in changes:
            raise ValueError("Unexpected totals for the built-in example")
        # Only the two source names should appear in the published log.
        files = {"before.xlsx": "采购清单-初稿.xlsx", "after.xlsx": "采购清单-修订.xlsx"}
        for name, label in files.items():
            changes = changes.replace(str(SAMPLE / name), label)
            if label not in changes:
                raise ValueError(f"Missing source filename: {name}")
        DEST.parent.mkdir(exist_ok=True)
        with ZipFile(DEST, "w", ZIP_DEFLATED) as archive:
            for name, label in files.items():
                archive.write(SAMPLE / name, "订单对比示例/" + label)
            guide = (SAMPLE / "试用说明.txt").read_text(encoding="utf-8")
            archive.writestr("订单对比示例/试用说明.txt", guide.encode("utf-8-sig"))
            archive.write(excel, "订单对比示例/示例报告/diff.xlsx")
            archive.writestr("订单对比示例/示例报告/changes.txt", changes)


if __name__ == "__main__":
    package(Path(sys.argv[1]).resolve())
