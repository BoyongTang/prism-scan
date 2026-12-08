"""Measure available backends and external tools on valid and dirty NDJSON."""

import argparse
from dataclasses import dataclass
from datetime import datetime
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import shlex
import shutil
from statistics import median
import subprocess
import sys
import tempfile
import time

from generate_query_bench import generate


FILTER = '.status >= 500 and .service == "auth"'
AGGREGATE = '.status >= 500 | stats(.latency_ms)'
JQ_STATS = """reduce inputs as $r
  ({matched_records:0, numeric_count:0, sum:0, min:null, max:null};
   if $r.status >= 500 then
     .matched_records += 1 | .numeric_count += 1 | .sum += $r.latency_ms |
     (if .min == null or $r.latency_ms < .min then .min = $r.latency_ms else . end) |
     (if $r.latency_ms > .max then .max = $r.latency_ms else . end)
   else . end)
  | .mean = (if .numeric_count > 0 then .sum / .numeric_count else null end)"""


def command_text(*args):
    return subprocess.check_output(args, text=True).strip()


def machine():
    if sys.platform == "darwin":
        cpu = command_text("sysctl", "-n", "machdep.cpu.brand_string")
        ram = int(command_text("sysctl", "-n", "hw.memsize"))
        os_name = "macOS " + platform.mac_ver()[0]
    else:
        info = Path("/proc/cpuinfo")
        cpu = platform.machine()
        if info.exists():
            for line in info.read_text().splitlines():
                if line.startswith("model name"):
                    cpu = line.partition(":")[2].strip()
                    break
        ram = os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")
        os_name = platform.platform()
    return f"{cpu}, {ram / (1 << 30):.1f} GiB RAM, {os_name}, {platform.machine()}, page {os.sysconf('SC_PAGE_SIZE')} B"


def row_summary(path):
    # jq compacts the final record's padding. Ignore trailing JSON whitespace only.
    digest = hashlib.sha256()
    count = 0
    with path.open("rb") as rows:
        for row in rows:
            digest.update(row.rstrip(b" \t\r\n") + b"\n")
            count += 1
    return count, digest.hexdigest()


def check_stats(value, source):
    wanted = dict(matched_records=source["errors"], numeric_count=source["errors"],
                  sum=source["latency_sum"], min=source["latency_min"], max=source["latency_max"])
    for key, expected in wanted.items():
        if value[key] != expected:
            raise ValueError(f"{key}: {value[key]} != {expected}")
    count = source["errors"]
    mean = value["mean"]
    if (count and not math.isclose(mean, wanted["sum"] / count, rel_tol=1e-12)) or (not count and mean is not None):
        raise ValueError(f"bad mean: {mean}")
    return str(count)


SEED = 0x505249534D5F5031
BIN = Path("target/release/prism-cli").resolve()
ENGINES = ("auto", "scalar", "simd", "metal", "vulkan")
SEMANTICS = ("bytes_scanned", "clean_quotes", "structural_chars", "record_newlines",
             "records", "unclosed_string_at_eof", "trailing_backslash_carry_at_eof")


@dataclass
class Trial:
    workload: str
    tool: str
    mode: str
    command: list


def engine_info(directory, require_wgpu):
    # A complete, aligned tile exercises both pipeline initialization and dispatch.
    probe = directory / "probe.ndjson"
    probe.write_bytes(b"{}\n " * 8192)
    devices = {}
    for engine in ENGINES:
        run = subprocess.run([BIN, "scan", probe, "--engine", engine, "--stats", "--json",
                              "--verify-oracle"], capture_output=True, text=True)
        if run.returncode:
            missing = {"vulkan": "no suitable wgpu compute adapter",
                       "metal": "no suitable unified-memory Metal device"}
            if engine in missing and missing[engine] in run.stderr and not (require_wgpu and engine == "vulkan"):
                continue
            raise RuntimeError(f"failed to verify {engine}: {run.stderr}")
        summary = json.loads(run.stdout)
        if summary["oracle_verified"] is not True:
            raise ValueError(f"failed probe oracle for {engine}")
        devices[engine] = next((line for line in run.stderr.splitlines()
                                if line.startswith("adapter=")), summary["backend"])
    return devices


def oracle_scan(path):
    result = subprocess.check_output([BIN, "scan", path, "--engine", "scalar",
                                      "--threads", "1", "--verify-oracle", "--json"])
    value = json.loads(result)
    if value["oracle_verified"] is not True or value["bytes_scanned"] != path.stat().st_size:
        raise ValueError(f"invalid reference for {path}")
    return {key: value[key] for key in SEMANTICS}


def physical_lines(path):
    with path.open("rb") as source:
        return sum(block.count(b"\n") for block in iter(lambda: source.read(4 << 20), b""))


def suite(clean, dirty):
    cases = []
    for workload, path in (("W1 valid", clean), ("W1 dirty", dirty)):
        cases.append(Trial(workload, "wc", "lines", ["wc", "-l", path]))
        cases.extend(Trial(workload, e, "scan", [BIN, "scan", path, "--engine", e, "--json"]) for e in ENGINES)
    cases.extend([
        Trial("W2 valid", "jq", "rows", ["jq", "-c", "select(" + FILTER + ")", clean]),
        Trial("W2 valid", "rg", "regex", ["rg", "--no-config", "--color", "never",
             "--no-line-number", "--no-filename", '"status":50[0-9]', clean]),
    ])
    cases.extend(Trial("W2 valid", e, "rows", [BIN, "query", FILTER, clean, "--engine", e]) for e in ENGINES)
    cases.append(Trial("W3 valid", "jq", "stats", ["jq", "-n", JQ_STATS, clean]))
    cases.extend(Trial("W3 valid", e, "stats", [BIN, "query", AGGREGATE, clean, "--engine", e]) for e in ENGINES)
    return cases


def validate(case, output, references, counts, source):
    if case.mode == "lines":
        count = int(output.read_bytes().split()[0])
        if count != counts[case.workload]:
            raise ValueError(f"physical line count differs: {count}")
    elif case.mode == "scan":
        value = json.loads(output.read_bytes())
        if any(value[k] != v for k, v in references[case.workload].items()):
            raise ValueError(f"lexical output differs: {value}")
        return value["records"], value["backend"]
    elif case.mode == "stats":
        count = int(check_stats(json.loads(output.read_bytes()), source))
    else:
        count, digest = row_summary(output)
        if case.mode == "regex":
            if count != source["errors"]:
                raise ValueError("regex must match all 500–509 status rows in this corpus")
        elif (count, digest) != (source["auth_errors"], source["auth_sha256"]):
            raise ValueError(f"ordered filter output differs: {count}, {digest}")
    return count, case.tool


def benchmark(args, directory):
    clean, dirty = directory / "events.ndjson", directory / "dirty.ndjson"
    stdout = directory / "stdout"
    devices = engine_info(directory, args.wgpu)
    source = generate(clean, args.bytes, SEED)
    subprocess.run([BIN, "datagen", "--output", dirty, "--target-bytes", str(args.bytes),
                    "--seed", hex(SEED), "--dirty-ratio", "0.15"], check=True, stdout=subprocess.DEVNULL)
    references = {name: oracle_scan(path) for name, path in (("W1 valid", clean), ("W1 dirty", dirty))}
    counts = {"W1 valid": physical_lines(clean), "W1 dirty": physical_lines(dirty)}
    if counts["W1 valid"] != source["records"] or references["W1 valid"]["records"] != source["records"]:
        raise ValueError("record count disagrees with standard NDJSON generator")
    tools = {}
    for prog in ("wc", "jq", "rg"):
        path = shutil.which(prog)
        if path:
            version = subprocess.run([path, "--version"], capture_output=True, text=True)
            tools[prog] = version.stdout.splitlines()[0] if version.returncode == 0 and version.stdout else path
    cases = suite(clean, dirty)
    samples = [[] for _ in cases]
    outcomes = {}
    routes = {}
    for iteration in range(args.runs):
        for j in range(len(cases)):
            i = (j + iteration * 3) % len(cases)
            case = cases[i]
            if case.tool not in tools and case.tool not in devices:
                continue
            print(f"Round {iteration + 1}/{args.runs} | {case.workload} | {case.tool}", file=sys.stderr, flush=True)
            with stdout.open("wb") as sink:
                start = time.perf_counter_ns()
                rc = subprocess.run(case.command, stdout=sink).returncode
                elapsed = time.perf_counter_ns() - start
            if rc and not (case.mode == "regex" and rc == 1 and source["errors"] == 0):
                raise subprocess.CalledProcessError(rc, case.command)
            count, backend = validate(case, stdout, references, counts, source)
            if case.mode == "scan":
                previous = routes.setdefault((case.workload, case.tool), backend)
                if previous != backend:
                    raise ValueError("scan dispatch changed between runs")
            samples[i].append(elapsed)
            outcomes[i] = count

    report = [
        "# v0.1.0 · 跨后端与外部工具基准", "",
        f"实测时间 {datetime.now().astimezone().isoformat(timespec='seconds')}。{machine()}。",
        f"构建工具链为 {command_text('rustc', '--version')}，release 二进制 SHA-256 为 "
        f"\x60{hashlib.sha256(BIN.read_bytes()).hexdigest()}\x60。", "",
        "本机工具为 " + "，".join(f"{k}（{tools.get(k, 'N/A')}）" for k in ("wc","rg","jq")) + "。",
        f"跨平台着色器设备报告为 \x60{devices.get('vulkan', 'N/A')}\x60。", "",
        f"两份输入各 {args.bytes:,} 字节，种子 \x60{SEED:#x}\x60。标准输入由字段生成器生成，"
        f"含 {source['records']:,} 条合法记录；脏输入使用 CLI 的六模板生成器和 0.15 脏数据比例。"
        f"脏输入有 {counts['W1 dirty']:,} 个物理 LF，标量连续 oracle 识别出 "
        f"{references['W1 dirty']['records']:,} 条逻辑记录。", "",
        "计时单位为独立进程从启动至退出的墙钟时间，含设备初始化、文件映射、计算和 stdout 写入本地临时文件。"
        "计时前分别用标量连续 oracle 校验两个输入，保留系统自然页缓存。各轮轮换起始命令，"
        "每次输出校验在计时外进行。GB/s 和 GiB/s 均用完整输入字节数除以中位时间。", "",
        "| 负载 | 工具或引擎 | 已核验计数 | 各轮耗时（ms） | 中位 ms | GB/s | GiB/s |",
        "| --- | --- | ---: | --- | ---: | ---: | ---: |",
    ]
    for i, c in enumerate(cases):
        if not samples[i]:
            report.append(f"| {c.workload} | {c.tool} | N/A | N/A | N/A | N/A | N/A |")
            continue
        ns = median(samples[i])
        times = " / ".join(f"{t / 1e6:.3f}" for t in samples[i])
        report.append(f"| {c.workload} | {c.tool} | {outcomes[i]:,} | {times} | {ns / 1e6:.3f} | "
                      f"{args.bytes / ns:.4f} | {args.bytes / (1 << 30) * 1e9 / ns:.4f} |")

    report.extend(["", "## 负载和判定", "",
        "- W1 中 wc 计物理 LF，Prism 还识别被字符串包住的换行并统计结构符。每轮扫描的七项词法结果"
        "均与独立连续 oracle 相同。两个文件各引擎的实际后端如下。", "",
        "| 输入 | " + " | ".join(ENGINES) + " |",
        "| --- | " + " | ".join("---" for _ in ENGINES) + " |"])
    for work in references:
        report.append(f"| {work} | " + " | ".join(routes.get((work,e), "N/A") for e in ENGINES) + " |")
    report.extend(["",
        f"- W2 查询 \x60{FILTER}\x60。生成器独立记录 {source['auth_errors']:,} 条预期命中及有序输出 SHA-256 "
        f"\x60{source['auth_sha256']}\x60。对 jq 与每个 Prism 后端逐次校验行数和摘要，忽略行尾的 JSON 空白。"
        f"rg 的正则仅约束状态码，在本数据集中命中所有服务的 {source['errors']:,} 条记录。",
        f"- W3 查询 \x60{AGGREGATE}\x60，jq 以 reduce inputs 流式聚合。匹配数和有效数均为 {source['errors']:,}，"
        f"sum 为 {source['latency_sum']:,}，min 为 {source['latency_min']}，max 为 {source['latency_max']}。"
        "每轮还以 1e-12 相对容差校验均值。", ""])
    if "jq" in tools:
        for work in ("W2 valid", "W3 valid"):
            timings = {c.tool: median(samples[i]) for i,c in enumerate(cases) if c.workload == work and samples[i]}
            report.append(f"- {work} 的 jq / Prism auto 中位耗时比为 {timings['jq']/timings['auto']:.2f}×。")

    if "vulkan" in devices:
        run = subprocess.run([BIN, "scan", dirty, "--engine", "vulkan", "--repeat", "5", "--batch-mb", "32",
                              "--verify-oracle", "--json", "--stats"], capture_output=True, text=True, check=True)
        v = json.loads(run.stdout)
        if v["oracle_verified"] is not True or any(v[k] != n for k,n in references["W1 dirty"].items()):
            raise ValueError("five-run WGSL scan failed oracle verification")
        report.extend(["", "## WGSL 脏输入核心扫描", "",
            "在同一映射上重复五次，包含主机填充、设备拷贝、着色器执行、回读及归约。"
            f"各轮 scan_ms 为 {v['scan_ms_runs']}，中位 {v['scan_ms_median']:.6f} ms，"
            f"{v['GB/s']:.4f} GB/s / {v['GiB/s']:.4f} GiB/s。五轮均通过 oracle。", "",
            "~~~text",run.stderr.rstrip(),"~~~"])
    report.extend(["", "## 复现", "", "~~~sh",
        f"./scripts/bench_competitors.sh --bytes {args.bytes} --runs {args.runs}" + (" --wgpu" if args.wgpu else ""),
        "~~~", "", "以下为计时命令。VALID 和 DIRTY 分别指向临时标准数据集和脏数据集。", "", "~~~sh"])
    aliases = {BIN:"prism-cli", clean:"VALID", dirty:"DIRTY"}
    for c in cases:
        report.append(shlex.join([str(aliases.get(arg,arg)) for arg in c.command]))
    return "\n".join(report + ["~~~", ""])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bytes", type=int, default=1 << 30)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--wgpu", action="store_true", help="require an available WGSL adapter")
    parser.add_argument("--output", type=Path, help="write the report after every check passes")
    args = parser.parse_args()
    if args.runs < 1 or args.bytes < 256:
        parser.error("--runs must be positive and --bytes at least 256")
    with tempfile.TemporaryDirectory(prefix="prism-competitors-", dir="/tmp") as tmp:
        report = benchmark(args, Path(tmp))
    if args.output:
        args.output.write_text(report, encoding="utf-8")
    else:
        print(report)


if __name__ == "__main__":
    main()
