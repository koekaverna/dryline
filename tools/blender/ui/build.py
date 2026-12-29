"""Rebuilds everything in assets/ui. `python -B build.py` (numpy and Pillow; no Blender)."""
import frames
import icons
import title

frames.panel()
for state in ("", "hover", "on"):
    frames.button(state)
    frames.card(state)
for make in icons.ALL.values():
    make()
title.title("СУХОЙ ФРОНТ", "title_ru.png", 0.055, 7)
title.title("DRYLINE", "title_en.png", 0.22, 8, reach=0.7, span=0.78)
