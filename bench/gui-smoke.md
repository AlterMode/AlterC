# GUI v2 macOS smoke

- date: 2026-12-31T09:37:45Z
- host: Darwin arm64, 27.3
- profile: release
- private_skylight: 0

```text
PERMISSIONS accessibility=true screen_recording=true
TASK name=observe_textedit ok=true ms=244 detail=snapshot=1 elements=11 truncated=false
TASK name=observe_query_paging ok=true ms=28 detail=snapshot=2 matched=2 returned=2 truncated=false
TASK name=set_value_textedit ok=true ms=160 detail=snapshot=4 value_bytes=21 elapsed=87ms
TASK name=type_text_and_key ok=true ms=439 detail=snapshot=6 value_bytes=22 steps=3
TASK name=wait_for_text ok=true ms=109 detail=snapshot=8 waited=36ms
TASK name=select_text ok=true ms=156 detail=snapshot=10 elapsed=86ms
TASK name=observe_screenshot ok=true ms=174 detail=snapshot=11 png_bytes=16156 size=656x422
TASK name=observe_calculator ok=true ms=154 detail=snapshot=12 elements=64 buttons=54
TASK name=act_calculator_sequence ok=true ms=807 detail=snapshot=14 steps=6
TASK name=stale_snapshot_rejected ok=true ms=130 detail=expected_snapshot=15 current_snapshot=16 untouched=true
TASK_RESULT name=observe_textedit ok=true
TASK_RESULT name=observe_query_paging ok=true
TASK_RESULT name=set_value_textedit ok=true
TASK_RESULT name=type_text_and_key ok=true
TASK_RESULT name=wait_for_text ok=true
TASK_RESULT name=select_text ok=true
TASK_RESULT name=observe_screenshot ok=true
TASK_RESULT name=observe_calculator ok=true
TASK_RESULT name=act_calculator_sequence ok=true
TASK_RESULT name=stale_snapshot_rejected ok=true
SUMMARY passed=10/10 total_ms=2405 private_skylight=false
```
