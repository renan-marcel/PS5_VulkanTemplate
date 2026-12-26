# 01. Visão geral

O repositório produz dois títulos homebrew para o PS5. Os dois desenham com **Vulkan 1.4** pelo
**RADV**, o driver do Mesa, que vai ligado dentro do próprio título: o console não tem Vulkan.

| Título | ID | Código | Conteúdo |
| --- | --- | --- | --- |
| Vulkan Template | PPSA99130 | C++ (`ps5/`, `base/`, `examples/`) | 16 amostras, 21 telas do kit de interfaces e a base para títulos novos |
| Vulkan Rust Samples | PPSA99230 | Rust (`rust/`) | As mesmas amostras e telas, e mais 35 amostras |

Eles têm IDs diferentes e podem ficar instalados juntos.

## Projetos de que depende

| Projeto | Papel |
| --- | --- |
| PS5_PayloadSDK (v1.7.2) | Compiladores e a camada de plataforma: memória, libc, log |
| PS5_Mesa | RADV com a parte do PS5: memória da GPU e saída de vídeo |
| PS5_Vulkan | Compila o RADV, liga e empacota o título; em `rust/vulkan`, as crates `ps5-vulkan` (camada Vulkan segura) e `mock-driver` (driver simulado dos testes) |
| PS5_VKHomebrewUI | O kit de interfaces original, em C++ |

As revisões usadas ficam presas: em `rust/Cargo.toml` as das crates, em
[rust/NOTICE.md](../rust/NOTICE.md) as da versão publicada.

## Pastas

| Pasta | Origem | Conteúdo |
| --- | --- | --- |
| `rust/` | deste fork | O título em Rust: crates, ferramentas, imagens de referência |
| `ps5/` | PS5_VulkanTemplate | O título em C++: lançamento, menu, controle, compilação e testes |
| `ps5/ui/` | PS5_VulkanTemplate | Módulo opcional do kit de interfaces em C++ |
| `base/` | Sascha Willems | Classe base dos exemplos, com os ganchos do PS5 em `VK_EXAMPLE_PS5` |
| `examples/` | Sascha Willems | Os exemplos em C++; o PS5 usa só os listados em `ps5/src/samples.cpp` |
| `shaders/glsl/` | os dois | GLSL e SPIR-V. Os que só o título em Rust usa ficam em `shaders/glsl/rust` |
| `external/` | terceiros | glm, Dear ImGui, libktx, tinygltf e cabeçalhos do Vulkan |
| `skills/` | PS5_VulkanTemplate | Conhecimento para agentes de código |
| `site/` | deste fork | A página do projeto no GitHub Pages |
| `docs/` | deste fork | Esta documentação |
| `.github/workflows/` | os dois | CI, publicação e página |
| `android/`, `apple/`, `openharmony/` | Sascha Willems | Projetos de outras plataformas, que o PS5 não usa |

## Automação

| Arquivo | O que faz |
| --- | --- |
| `rust.yml` | Em cada pull request: `lint`, `test`, `host` (imagens) e `release` do título em Rust |
| `rust-release.yml` | Em uma tag `rust-v*`: compila os dois títulos e prepara a versão como rascunho |
| `pages.yml` | Atualiza a página do projeto a partir da `main`. A própria página pergunta ao GitHub qual é a última versão |
| `build.yml` | A compilação para PC dos exemplos originais. Só roda na branch `master`, que este fork não usa |

## Licenças

- Exemplos, `base/` e `ps5/` (fora de `ps5/ui`): MIT.
- `rust/` e `ps5/ui/`: GPL-3.0-or-later.
- Modelos, texturas e sons: um por um em [ps5/ASSETS.md](../ps5/ASSETS.md) e
  [rust/NOTICE.md](../rust/NOTICE.md).
