# Inventário antes do laboratório

Estado de partida do roteiro de 46 etapas (PS5 Vulkan Kit Unificado), medido em 24/12/2026.
Serve para saber o que já existe e o que uma etapa pode ter quebrado.

## Revisões

| Parte | Revisão | Onde está fixada |
| --- | --- | --- |
| Amostras (`develop`) | `abb72e4e`, versão 1.0.0 | este repositório |
| Crate `ps5-vulkan` e `mock-driver` | `391b0fcb` | `rust/Cargo.toml` |
| Receita de ligação e partida (PS5_Vulkan) | `cb669a2b` | `rust/tools/build-title.sh` |
| RADV (PS5_Mesa) | `1ba9874f` | `rust/tools/build-title.sh` |
| PS5_PayloadSDK | `6283b8bd` (v1.7.1) | `rust/tools/build-title.sh` |

Rust 1.91.1, edição 2024, alvo `x86_64-unknown-freebsd`. Nenhuma dependência mudou nesta etapa.
Não havia PR aberto em nenhum dos dois repositórios.

## Onde está cada coisa

| O quê | Onde |
| --- | --- |
| Abertura do dispositivo e recursos opcionais | `open_device` e `Extras`, em `crates/app/src/run.rs` |
| Laço de quadros, tela e captura | `play` e `Screen`, em `crates/app/src/run.rs` |
| Lista de amostras | `ALL`, em `crates/app/src/samples/mod.rs` |
| Menu | `crates/app/src/samples/menu.rs` |
| Ray query e estruturas de aceleração | `crates/app/src/samples/rayquery.rs` |
| Execução no PC | `crates/host/src/main.rs` |
| Falha em cada chamada Vulkan | `every_call_can_fail`, em `crates/app/src/tests.rs`, com o `mock-driver` da crate |
| Checagens | `tools/check.sh` e `.github/workflows/rust.yml` |
| Referências do demo em C++ | `ps5/reference/*.png` |
| Modelos e texturas | `ps5/assets.json`, `ps5/tools/generate_assets.py`, `tools/assets.py` |

## O que o roteiro pode reaproveitar

| Etapas | Já existe | Falta |
| --- | --- | --- |
| CAT, MENU | Menu com uma lista e filtro por recurso (`needs`) | Categorias |
| MET, RUN | Relógio de GPU na crate (`Timestamps`), com dois pontos por quadro | Mais pontos, estatística, tela e arquivos |
| IMG, VIEW | `Image` com uma view | Storage image e views por nível e por camada |
| PIPE, RT01 a RT13 | `AccelerationStructure`, construída uma vez, e `Binding::Scene` | Pipeline de ray tracing, SBT e atualização |
| A22, A23, A32 | `Target`, `cover`, G-buffer da `deferred`, desfoque da `bloom` | |
| A24, RT03 | `shadowmapping` e `rayquery`, com a mesma cena | |
| A25 | Leitor de glTF | Esqueleto e animação |
| A26, A31, L08 | `indirectdraw`, `instancing`, `meshshader`, `computeparticles` | |

Todas as candidatas de A21 a A30 e de RT01 a RT09 com nome igual a um exemplo de `examples/` têm
shaders em GLSL e SPIR-V em `shaders/glsl/`. Nenhuma delas existe em Rust.

## Linha de base

**PC**, llvmpipe (LLVM 19.1.7), com camadas de validação e de sincronização: 41 de 41 execuções sem
mensagem, diferença média de no máximo 0,87 em 255. Formatação, Clippy nos dois alvos, testes de
unidade, falha em cada chamada Vulkan e biblioteca do console: sem erro.

**PS5**, firmware 13.60, `RADV NAVI21`, 3840x2160 a 59,94 Hz: 41 de 41 execuções sem erro, com
status 0 no fim. As 20 amostras:

| Amostra | Quadros | Diferença média para o C++ |
| --- | --- | --- |
| `starter` | 359 | 0.00 |
| `gltfloading` | 299 | 0.00 |
| `shadowmapping` | 299 | 0.11 |
| `deferred` | 299 | 0.18 |
| `bloom` | 299 | 0.01 |
| `instancing` | 359 | 0.15 |
| `indirectdraw` | 60 | 0.12 |
| `multisampling` | 60 | 0.01 |
| `texturemipmapgen` | 299 | 0.12 |
| `pbrtexture` | 60 | 0.14 |
| `dynamicrendering` | 60 | 0.00 |
| `computeparticles` | 300 | 0.03 |
| `descriptorindexing` | 60 | 0.00 |
| `meshshader` | 60 | 0.01 |
| `rayquery` | 299 | 0.10 |
| `foundation` | 60 | sem referência |
| `uiscreen` | 302 | 0.06 |
| `uioverlay` | 302 | 0.01 |
| `imgui` | 60 | 0.06 |
| `uikit` | 300 | 0.06 |

As 21 telas da `uikit` ficaram entre 0.02 e 0.28. A quantidade de amostras e de telas é a mesma
do documento de contexto.

O título informa de 41 a 57 quadros por segundo nessas execuções. O número inclui o quadro da
captura e a espera do início, então não mede desempenho. Isso é trabalho das etapas MET e RUN.

## Como repetir

No PC, na pasta `rust`:

```bash
python tools/assets.py
bash tools/check.sh lint
bash tools/check.sh test
bash tools/check.sh host saida
bash tools/build-title.sh trabalho saida
```

No console, copie `saida/PPSA99230` para `/data/homebrew`, grave `test-run.txt` na pasta do título e
abra o título. Ele fecha sozinho e deixa `test-results.txt` e `screenshots`.

```text
sample all
reference
```

Só uma amostra: `sample rayquery`. Compare cada imagem com `tools/compare.py`, como explica o
[guia](../README.md#execução-de-teste-no-console).
