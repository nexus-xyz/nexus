"""PROTOTYPE, never merged: offline models for the sticky-notes design on the test book.

Reads book.json (written by `pdf_notes_measure::proto_book_facts`) and prints:
  1. margins and ground beside the pages at common zooms (where flags and the desk can sit);
  2. Fitts's-law movement times for flag sizes against a 32 px button;
  3. flag stacking: 60 clustered notes over the book and 10 on one page, per rail length and strategy;
  4. a keystroke-level model (KLM) of re-finding a passage with flags, the Notes list and search, with the search
     hits counted in the book's real text;
  5. KLM of the lift gestures.
These are models, not a user study.

Usage: python3 -I notes_model.py <path to book.json>
"""

import json
import math
import random
import re
import statistics as st
import sys

GAP = 8.0  # pdf_layout::GAP
TOOLBAR = 36.0  # pdf_toolbar::TOOLBAR

book = json.load(open(sys.argv[1]))
W, H = book[0]["w"], book[0]["h"]
text_pages = [p for p in book if p["glyphs"] > 300]


def pct(values, p):
    v = sorted(values)
    return v[min(len(v) - 1, int(round((len(v) - 1) * p)))]


def fit_width(view_w, spread):
    return (view_w - 2 * GAP) / (W * (2 if spread else 1))


# ---------------------------------------------------------------- 1. margins and ground
print("## 1. Margins and ground beside the pages (px)")
outer_left = [p["block"][0] for p in text_pages]
outer_right = [p["w"] - p["block"][2] for p in text_pages]
margin_pt = outer_left + outer_right
print(f"page {W:.0f} x {H:.0f} pt; text block side margins over {len(text_pages)} text pages: "
      f"min {min(margin_pt):.1f} pt, p5 {pct(margin_pt, .05):.1f}, median {st.median(margin_pt):.1f}")
views = [
    ("Continuous, 380 pane, fit width", 380, False, fit_width(380, False)),
    ("Continuous, 720 pane, fit width", 720, False, fit_width(720, False)),
    ("Continuous, 720 pane, 100%", 720, False, 1.0),
    ("Continuous, 1200 pane, 100%", 1200, False, 1.0),
    ("Continuous, 1200 pane, 58%", 1200, False, 0.58),
    ("Book, 720 pane, fit width", 720, True, fit_width(720, True)),
    ("Book, 1200 pane, 58%", 1200, True, 0.58),
    ("Book, 1440 pane, 58%", 1440, True, 0.58),
    ("Book, 1200 pane, fit width", 1200, True, fit_width(1200, True)),
]
print("| view | scale | ground each side | margin p5 | margin min |")
print("|---|---|---|---|---|")
ground_of = {}
for name, view_w, spread, s in views:
    pages_w = W * s * (2 if spread else 1)
    ground = max(GAP, (view_w - pages_w) / 2)
    ground_of[name] = (ground, s, view_w, spread)
    print(f"| {name} | {s:.2f} | {ground:.0f} | {pct(margin_pt, .05) * s:.0f} | {min(margin_pt) * s:.0f} |")

# ---------------------------------------------------------------- 2. Fitts
print("\n## 2. Fitts's law: flag size vs a 32 px button (Shannon form, smaller-of width)")
DEVICES = {"mouse": (0.10, 0.15), "trackpad": (0.20, 0.25)}  # (a s, b s/bit), typical published ranges


def mt(d, w, dev):
    a, b = DEVICES[dev]
    return a + b * math.log2(d / w + 1)


# Distances from the reading point (the text column's middle) to the outer edge where flags sit.
distances = {
    "Continuous 720 fit (page edge)": W * fit_width(720, False) / 2,
    "Continuous 1200 100%": W * 1.0 / 2,
    "Book 1440 58% (far edge)": W * 0.58 * 1.5,
    "Book 1440 58% (near edge)": W * 0.58 * 0.5,
}
sizes = [(16, 16), (20, 20), (20, 26), (24, 24), (28, 28), (32, 32), (24, 32)]
print("| flag (reach x height) | W | " + " | ".join(f"{k} D={v:.0f}" for k, v in distances.items()) + " |")
print("|---|---|" + "---|" * len(distances))
worst = {}
for reach, height in sizes:
    w = min(reach, height)
    cells = []
    for name, d in distances.items():
        ratios = [mt(d, w, dev) / mt(d, 32, dev) for dev in DEVICES]
        worst[(reach, height)] = max(worst.get((reach, height), 0), *ratios)
        cells.append(f"{mt(d, w, 'mouse') * 1000:.0f} ms (+{(ratios[0] - 1) * 100:.0f}% / tp +{(ratios[1] - 1) * 100:.0f}%)")
    print(f"| {reach} x {height} | {w} | " + " | ".join(cells) + " |")
print("worst ratio to a 32 px button over the distances and both devices:")
for k, v in worst.items():
    print(f"  {k[0]} x {k[1]}: +{(v - 1) * 100:.1f}%")

# ---------------------------------------------------------------- 3. stacking
print("\n## 3. Flag stacking")


def clustered_notes(rng, count=60, pages=len(book)):
    notes = []
    while len(notes) < count:
        centre = rng.randrange(pages)
        for _ in range(3 + rng.randrange(4)):
            if len(notes) >= count:
                break
            page = min(pages - 1, max(0, int(centre + (rng.random() - .5) * 12)))
            notes.append((page, 0.08 + 0.78 * rng.random()))
    return notes


def stack_sorted(ys, h, gap, push, top, bottom):
    """As pdf_notes_proto::stack: in height order, pushed down at most `push`, else merged."""
    out, floor = [], top
    for y in sorted(ys):
        want = min(max(y, top), bottom - h)
        at = max(want, floor)
        if at - want <= push and at + h <= bottom:
            out.append(at)
            floor = at + h + gap
        else:
            out.append(None)
    return out


def stack_nearest(items, h, gap, push, top, bottom):
    """Nearest pages first: each takes its height if free, else the nearest free slot within `push`, else merges."""
    taken = []
    placed = 0
    for y in [y for _, y in sorted(items)]:
        want = min(max(y, top), bottom - h)
        best = None
        for shift in sorted(set([0] + [s for s in range(1, int(push) + 1)] + [-s for s in range(1, int(push) + 1)]), key=abs):
            at = want + shift
            if at < top or at + h > bottom:
                continue
            if all(at + h + gap <= t or at >= t + h + gap for t in taken):
                best = at
                break
        if best is not None:
            taken.append(best)
            placed += 1
    return placed


rails = {
    "Book 58% (page 459 px)": H * 0.58,
    "Continuous 720 fit, rail = view (~760 px)": 760.0,
    "Continuous 380 fit, rail = view (~560 px)": 560.0,
}
print("| rail | flag h | mean flags/side | own flag, height order (mean, worst) | own flag, nearest first | max push |")
print("|---|---|---|---|---|---|")
for rail_name, rail in rails.items():
    for h in (20, 24, 28):
        own_sorted, own_near, sides, pushes = [], [], [], []
        for trial in range(300):
            rng = random.Random(trial)
            notes = clustered_notes(rng)
            here = rng.randrange(len(book))
            for side in ("behind", "ahead"):
                items = [(abs(p - here), f * rail) for p, f in notes if (p < here if side == "behind" else p > here)]
                if not items:
                    continue
                sides.append(len(items))
                slots = stack_sorted([y for _, y in items], h, 2, h, 0, rail)
                own_sorted.append(sum(s is not None for s in slots) / len(items))
                own_near.append(stack_nearest(items, h, 2, h, 0, rail) / len(items))
                ys = sorted(y for _, y in items)
                pushes.append(max([s - min(max(y, 0), rail - h) for s, y in zip(slots, ys) if s is not None] or [0]))
        print(f"| {rail_name} | {h} | {st.mean(sides):.1f} | {st.mean(own_sorted) * 100:.0f}% ({min(own_sorted) * 100:.0f}%) "
              f"| {st.mean(own_near) * 100:.0f}% ({min(own_near) * 100:.0f}%) | {max(pushes):.0f} px |")
# Ten notes on one page.
for rail_name, rail in rails.items():
    for spread_name, fs in (("spread down the page", [0.06 + 0.088 * n for n in range(10)]),
                            ("in its top third", [0.05 + 0.03 * n for n in range(10)])):
        slots = stack_sorted([f * rail for f in fs], 24, 2, 24, 0, rail)
        print(f"10 notes on one page, {spread_name}, {rail_name}, h 24: "
              f"{sum(s is not None for s in slots)} own flags, {sum(s is None for s in slots)} in bundles")

# ---------------------------------------------------------------- 4. re-finding (KLM)
print("\n## 4. Re-finding a noted passage (keystroke-level model + Fitts; a model, not a study)")
K, P, BB, M = 0.28, 1.1, 0.2, 1.35  # Card, Moran & Newell: average typist, point, click, mental
HOLD = 0.4  # flag preview delay (motion::HOLD_OFF, the link preview's)
words = []
page_text = [p["text"].lower() for p in book]
all_text = "\n".join(page_text)


def matches_before(word, start, target):
    """Matches ⌘G steps over, in find's order from page `start` (it wraps), before the first on page `target`."""
    count = 0
    for n in sorted(range(len(page_text)), key=lambda n: (n < start, n)):
        if n == target:
            return count
        count += page_text[n].count(word)
    return count


rng = random.Random(42)
freq = {}
for w in re.findall(r"[a-z]{5,}", all_text):
    freq[w] = freq.get(w, 0) + 1
rows = []
for trial in range(200):
    target = rng.choice(text_pages)["page"] - 1
    here = rng.randrange(len(book))
    tokens = re.findall(r"[a-z]{5,}", page_text[target])
    if len(tokens) < 12:
        continue
    at = rng.randrange(len(tokens) - 10)
    passage = tokens[at:at + 10]
    rare = min(passage, key=lambda w: freq.get(w, 0))
    typical = rng.choice(passage)
    for kind, word in (("rarest word", rare), ("a word of the passage", typical)):
        rank = matches_before(word, here, target) + 1
        # ⌘F, think, type, Enter, then ⌘G and a glance per page of hits before the target.
        t = 2 * K + M + len(word) * K + K + (rank - 1) * (2 * K + 0.5)
        rows.append((kind, rank, t, len(word)))
for kind in ("rarest word", "a word of the passage"):
    ranks = [r for k, r, _, _ in rows if k == kind]
    times = [t for k, _, t, _ in rows if k == kind]
    print(f"search by {kind}: hits before the target median {st.median(ranks) - 1:.0f} (p90 {pct(ranks, .9) - 1:.0f}); "
          f"time median {st.median(times):.1f} s, p90 {pct(times, .9):.1f} s")

flag_mt = mt(W * fit_width(720, False) / 2, 24, "mouse")
flag_own = M + flag_mt + BB
flag_checked = flag_own + 2 * (HOLD + 0.3 + M)  # two flags previewed before the right one
flag_bundle = M + flag_mt + HOLD + 0.6 + BB  # rest on the bundle, it fans, pick
list_visible = M + 3 * K + M + P + BB  # ⌥⌘N opens Notes, scan, click the row
list_filter = M + 3 * K + M + 6 * K + P + BB  # ... type a word of the note first
print(f"flag, its own and recognised: {flag_own:.1f} s  (M + Fitts {flag_mt * 1000:.0f} ms + click)")
print(f"flag, after previewing two others: {flag_checked:.1f} s")
print(f"flag in a bundle (rest, it fans out, pick): {flag_bundle:.1f} s")
print(f"Notes list, row in view: {list_visible:.1f} s; with a typed filter: {list_filter:.1f} s")
print("all methods add the jump itself (one frame) and, if wrong, Back (⌘[ = 2K = 0.6 s)")

# ---------------------------------------------------------------- 5. lift gestures (KLM)
print("\n## 5. Lift and put back (KLM)")
drag_mt = mt(250, 160, "mouse")  # the card dragged to a desk ~250 px away, landing anywhere on it
print(f"L on the note under the pointer: M + P + K = {M + P + K:.2f} s")
print(f"drag it off the page onto the desk: M + P + B + Fitts drag + B = {M + P + 0.1 + drag_mt + 0.1:.2f} s")
print(f"right-click menu, Lift to desk: M + P + BB + P(short, 0.6) + BB = {M + P + BB + 0.6 + BB:.2f} s")
print(f"Put back button under the lifted card: M + P + BB = {M + P + BB:.2f} s; L again on it: {M + P + K:.2f} s")
