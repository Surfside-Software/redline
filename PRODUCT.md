# Redline

<!-- impeccable:product-schema 1 -->

## Platform

Native desktop on Windows and Linux, including Wayland.

## Users

A reviewer walks through engineering drawings and sends precise feedback to a coding agent. The reviewer needs to keep the drawing in view while talking, panning, zooming and marking up individual sheets.

## Product purpose

Make it easy to communicate a set of revisions in one pass. A recipient should be able to find the reviewed revision, locate each mark on its sheet and connect it to the spoken request. One local review package is the main handoff.

## Operating context

Prioritize multi-page PDF plans. Keep TSDraft SVG input. Plan-first with collapsible sheet thumbnails and quick drawing tools. Users may point without making a permanent mark and may correct their instructions as they speak.

## Capabilities and constraints

Use Rust and Rune for the UI. Keep source documents intact. Support both narrated and silent review. Keep exports local until the reviewer chooses how to share them. Identify sheets and coordinates explicitly. Keep the original separate from the reviewer's marks.

## Evidence on hand

The repository includes a fictional studio drawing and the TSDraft example set. Test data is illustrative. The Linux prototype recorded a spoken review with a virtual microphone. Review accuracy on real projects is still an open question.
