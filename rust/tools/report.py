#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare the results of `sample scenarios` from several computers.

    report.py [MODEL=]FOLDER... > report.md

Each folder holds the files of one run, as in `benchmarks`. bench.py checks every
file first. Fat, Slim and Pro always have a column, and what nobody measured is
written as such. Several folders may be of one console: the last one wins.
`fat=FOLDER` names the console of a run that did not have its `console` line.
"""
import contextlib
import io
import json
import sys
from pathlib import Path

import bench

LIST = Path(__file__).parent.parent / "crates/app/src/scenarios.txt"
CONSOLES = {"fat": "PS5 Fat", "slim": "PS5 Slim", "pro": "PS5 Pro"}
UNKNOWN = "PS5 (modelo não informado)"
ABSENT = "não medido"
TITLES = {
    "labs": "Laboratórios", "graphics": "Gráficos",
    "ways": "Ray query, pipeline e formas por fórmula", "scenes": "Cena dos raios (BLAS e TLAS)",
    "shadows": "Sombras", "reflections": "Reflexos", "glass": "Vidro",
    "occlusion": "Oclusão ambiente", "bounces": "Luz rebatida", "filters": "Filtros",
    "paths": "Path tracing", "hybrid": "Cena híbrida",
}


def scenarios():
    """Names by subject, in the order of the list."""
    found = {}
    for line in LIST.read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            subject, name = [part.strip() for part in line.split("|")[:2]]
            found.setdefault(subject, []).append(name)
    return found


def column(document):
    """The computer that made a document."""
    if document["program"]["system"] != "PS5":
        return document["gpu"]["name"]
    console = document["console"]
    return CONSOLES[console["model"]] if console else UNKNOWN


def number(value, digits=2):
    return f"{value:.{digits}f}".replace(".", ",")


def milliseconds(values):
    return number(bench.summary(values)["p50"] / 1e6) if values else ABSENT


def state(document):
    """Why there are no numbers, or None."""
    if document["omitted"]:
        return "sem suporte na GPU"
    if document["failure"]:
        return f"falhou: {document['failure']}"
    return None


def times(series, key):
    """Of the measured frames of several series."""
    frames = (f for s in series for f in s["frames"] if f["measured"])
    return [f[key] for f in frames if f[key] is not None]


def cells(document):
    """GPU, frame, creation the first time and later, memory, and what ran."""
    series = document["series"]
    last = series[-1]
    later = [s["create_ns"] for s in series[1:]]
    frame = times(series, "interval_ns")
    counters = {k: v for k, v in last["counters"].items() if not k.endswith("_bytes")}
    ran = [last["mode"]] * bool(last["mode"]) + [f"{k} = {v}" for k, v in counters.items()][:6]
    return [
        milliseconds(times(series, "gpu_ns")),
        f"{milliseconds(frame)} / {number(bench.summary(frame)['p99'] / 1e6)}" if frame else ABSENT,
        number(series[0]["create_ns"] / 1e6, 0),
        number(bench.summary(later)["p50"] / 1e6, 0) if later else ABSENT,
        number(last["memory_bytes"] / 2**20, 0),
        "; ".join(ran).replace("|", "/"),
    ]


def until_done(series):
    """Seconds until a picture that adds up has all its paths, on the GPU and in all."""
    if "samples_per_pixel" not in series["counters"]:
        return None
    gpu = [f["gpu_ns"] for f in series["frames"]]
    whole = [f["interval_ns"] or 0 for f in series["frames"]]
    # The first frame has no frame before it, so its own work stands for it.
    whole[0] = whole[0] or sum(series["frames"][0][k] for k in ("cpu_ns", "wait_ns", "present_ns"))
    return (series["counters"]["samples_per_pixel"],
            None if None in gpu else sum(gpu) / 1e9, sum(whole) / 1e9)


def leaks(document):
    """Whether memory grew from one creation to the next."""
    held = [s["memory_bytes"] for s in document["series"]]
    return len(held) > 1 and held[-1] > held[1 if len(held) > 2 else 0]


def load(folder):
    found = {}
    model, _, rest = folder.partition("=")
    known = CONSOLES.get(model) if rest else None
    folder = rest if known else folder
    paths = sorted(Path(folder).glob("*.json"))
    if not paths:
        sys.exit(f"{folder}: no results")
    for path in paths:
        # Its summary would mix with the report.
        with contextlib.redirect_stdout(io.StringIO()):
            problem = bench.check(path)
        if problem:
            sys.exit(problem)
        document = json.loads(path.read_text(encoding="utf-8"))
        name = column(document)
        name = known if known and name == UNKNOWN else name
        found.setdefault(name, {})[path.stem] = document
    return found


def about(name, documents):
    """One line on how a computer was measured."""
    if not documents:
        return f"| {name} | {ABSENT} | | | | | |"
    runs = [d for d in documents.values() if d["series"]] or list(documents.values())
    one = runs[0]
    several = lambda values: ", ".join(sorted(set(values)))
    protocols = several(f"{d['protocol']['warmup']} + {d['protocol']['frames']} x "
                        f"{d['protocol']['repeats']}" for d in runs)
    version = ".".join(map(str, one["gpu"]["vulkan"]))
    return (f"| {name} | {(one['console'] or {}).get('firmware', 'não informado')} | "
            f"{one['gpu']['name']}, driver {one['gpu']['driver']:#x}, Vulkan {version} | "
            f"{several(str(d['program']['commit'] or 'não informado')[:8] for d in runs)} / "
            f"{several(str(d['program']['layer'])[:8] for d in runs)} | "
            f"{several('{}x{}'.format(*d['screen']) for d in runs)} | {protocols} | "
            f"{', '.join(one['missing']) or 'nada'} |")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    results = {name: {} for name in CONSOLES.values()}
    for folder in sys.argv[1:]:
        for name, documents in load(folder).items():
            results.setdefault(name, {}).update(documents)
    print("# Comparação dos cenários\n")
    print(f"Esquema `{bench.SCHEMA}`. Tempos em milissegundos, medianas dos quadros medidos de "
          "todas as repetições. A primeira criação lê arquivos e compila pipelines; as seguintes "
          "encontram os caches quentes. As sementes são fixas: os números aleatórios dependem só "
          "do pixel e do quadro.\n")
    print("| Aparelho | Firmware | GPU | Commits (amostras / camada) | Tela | "
          "Aquecimento + quadros x repetições | Falta na GPU |")
    print("| --- | --- | --- | --- | --- | --- | --- |")
    for name, documents in results.items():
        print(about(name, documents))
    grown, waits = [], []
    for subject, names in scenarios().items():
        print(f"\n## {TITLES[subject]}\n")
        print("| Cenário | Aparelho | GPU | Quadro (p50 / p99) | Primeira criação | "
              "Criação seguinte | Memória (MB) | O que rodou |")
        print("| --- | --- | --- | --- | --- | --- | --- | --- |")
        for scenario in names:
            for computer, documents in results.items():
                document = documents.get(scenario)
                reason = state(document) if document else ABSENT
                found = [reason] + [""] * 5 if reason else cells(document)
                print(f"| `{scenario}` | {computer} | {' | '.join(found)} |")
                if document and not reason:
                    grown += [f"`{scenario}` em {computer}"] * leaks(document)
                    waits += [(scenario, computer, s["repetition"], *done)
                              for s in document["series"] if (done := until_done(s))]
    if waits:
        print("\n## Tempo até a imagem do path tracing ficar pronta\n")
        print("| Cenário | Aparelho | Repetição | Amostras por pixel | GPU (s) | Total (s) |")
        print("| --- | --- | --- | --- | --- | --- |")
        for scenario, computer, repetition, samples, gpu, whole in waits:
            on = ABSENT if gpu is None else number(gpu)
            print(f"| `{scenario}` | {computer} | {repetition + 1} | {samples} | {on} | {number(whole)} |")
    print("\n## Memória entre criações\n")
    print("Cresceu em: " + ", ".join(grown) + "." if grown else
          "Nenhum cenário medido com mais de uma repetição terminou com mais memória do que antes.")


if __name__ == "__main__":
    main()
