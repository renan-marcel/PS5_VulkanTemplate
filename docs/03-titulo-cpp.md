# 03. Título em C++

Os exemplos continuam sendo os de Sascha Willems. O que muda neles para o PS5 fica entre
`VK_EXAMPLE_PS5`, para que atualizações do projeto original entrem sem conflito.

| Parte | Arquivo |
| --- | --- |
| Entrada do título, tela inicial e execuções de teste | `ps5/src/main.cpp` |
| Menu das amostras | `ps5/src/launcher.cpp` |
| Lista das amostras, e quais aparecem no menu | `ps5/src/samples.cpp` |
| Controle, captura de imagem e laço da classe base | `ps5/src/example_ps5.cpp` |
| Console: log, controle, som, relógio e saída | `ps5/src/platform.h` e `platform.c` |

- Cada amostra é compilada em um namespace próprio, porque todas têm uma classe `VulkanExample`.
- Não há carregador de Vulkan: o volk recebe as funções direto do RADV.
- As telas do kit vêm do PS5_VKHomebrewUI, em um módulo separado (`ps5/ui`), por causa da licença.

## Criar um título novo

O C++ é a base oficial para títulos novos, com um comando:

```bash
python3 ps5/tools/new-title.py ../PS5_MeuTitulo --title-id PPSA99121 --name "Meu Título"
```

`--ui` parte de uma tela do kit em vez do modelo 3D. O resultado passa a ser GPL.

## Relação com o título em Rust

As imagens do C++ em `ps5/reference` são o gabarito das amostras que os dois têm. As 35 amostras
novas não têm versão em C++: o gabarito delas foi desenhado no PC e está em `rust/reference`.

O funcionamento completo, as ferramentas e as medições estão em [ps5/README.md](../ps5/README.md).
