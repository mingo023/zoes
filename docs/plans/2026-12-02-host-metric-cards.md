# Host metric cards

Redraws Settings › Hosts' host detail as a grid of metric cards (CPU, Memory, GPU, Disk, Network, Battery), each a headline figure, three facts and the minute as bars, then Memory by Type, Memory by App and Power by App as donuts. Builds on `2026-11-30-host-monitor.md`; the header, Live/Paused, process list and host rows stay.

## Wire: optional additions to `stats` (cap `stats.v1` unchanged)

```json
"cpu": { "busy": 1, "total": 1, "user": 1, "system": 1 },
"gpu": { "name": "Apple M1", "util": 8, "mem": 433799168 },
"battery": { "pct": 61, "external": false, "charging": false, "minutes": 131, "powerMw": 19500, "health": 89 },
"procs": [{ "energyNj": 6982499 }]
```

- `cpu.user` / `cpu.system`: cumulative ticks, shares of `busy`. macOS: user+nice, system. Linux: user+nice, system+irq+softirq.
- `gpu` (macOS): the first `IOAccelerator` with `PerformanceStatistics`: `Device Utilization %`, `In use system memory`, `model`.
- `battery` (macOS laptops): `AppleSmartBattery`. `minutes` is left out while the OS is still working it out (65535). `powerMw` is the whole machine's draw (`PowerTelemetryData.SystemLoad`, else voltage × amperage). `health` is nominal over design capacity.
- `procs[].energyNj` (macOS): `proc_pid_rusage` `ri_energy_nj`, cumulative. Other users' processes leave it out unless pocketd is root.
- Every field is omitted when unknown, so an older pocketd, a Linux host, a desktop Mac and an older desktop all keep working. A card or breakdown whose data is missing doesn't show.

## Desktop

- `hosts::stats`: `Sample` gains the CPU split, GPU and battery; process rows gain milliwatts from energy between two lists; `Series::apps` groups rows by the outermost `.app` bundle in their command, else by name.
- No history is kept, so the design's "Today" and "Last 7 Days" figures read from what the host counts: averages and peaks over the minute, and totals since boot (Total Written, Received, Sent).
- Six cards make two rows of three; four make two rows of two. The breakdowns follow the same columns.
