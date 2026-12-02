import re
from pathlib import Path

Rules = list[tuple[re.Pattern, str]]


def load_dict(path: Path) -> Rules:
    """Lines `from -> to`; `#` comments and blank lines are skipped."""
    if not path.exists():
        return []
    rules = []
    for line in path.read_text().splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "->" not in line:
            continue
        src, dst = (s.strip() for s in line.split("->", 1))
        # \b breaks on non-word edges like "c++", so use lookarounds
        rules.append((re.compile(r"(?<!\w)" + re.escape(src) + r"(?!\w)", re.I), dst))
    return rules


def apply_dict(text: str, rules: Rules) -> str:
    for pattern, dst in rules:
        text = pattern.sub(lambda _: dst, text)
    return text
