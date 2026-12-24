# Amostras Vulkan em Rust para PS5

Versão em Rust do demo deste repositório. Ela roda no console com RADV, usa a
camada segura [`ps5-vulkan`](https://github.com/renan-marcel/PS5_Vulkan) e fica
toda nesta pasta. O demo em C++ não muda.

O título é **PPSA99230**, então convive com o original (PPSA99130).

## Etapas

| Etapa | Conteúdo | Estado |
| --- | --- | --- |
| 1. Fundação | Tela, controle, saída correta, testes | Roda no PS5 |
| 2. `starter` | Modelo 3D com textura, luz e profundidade | Roda no PS5 |
| 3. Amostras comuns | `gltfloading`, `shadowmapping`, `deferred`, `bloom` | Rodam no PS5 |
| | `instancing`, `indirectdraw`, `multisampling`, `texturemipmapgen`, `dynamicrendering`, `computeparticles` | Rodam no PS5 |
| | `pbrtexture` | Roda no PS5 |
| 4. Amostras avançadas | `descriptorindexing`, `meshshader`, `rayquery` | Rodam no PS5 |
| 5. Menu | Escolha das amostras no console | Roda no PS5 |
| 6. Interfaces | `uiscreen`: tela inicial de um console, com o kit de interfaces | Roda no PS5 |
| | `uioverlay`: vida, objetivos, avisos e menu de pausa sobre uma cena 3D | Roda no PS5 |
| | `imgui`: janelas de ajustes sobre uma cena 3D | Roda no PS5 |
| | `uikit`: 21 telas completas do kit, com troca e painel de informações, e a biblioteca de componentes | Roda no PS5 |
| | `uikit`, `uiscreen` e `uioverlay`: sons, música, vibração, barra de luz e ajustes salvos | Roda no PS5 |

## Estrutura

| Pasta | Conteúdo |
| --- | --- |
| `crates/app` | As amostras e o laço de quadros. Não depende de plataforma. |
| `crates/kit` | O kit de interfaces: movimento, texto, formas e telas completas. Só escreve listas de desenho. |
| `shaders/kit` | Os shaders do kit, em GLSL e compilados. |
| `crates/ps5` | O título: entrada, memória, log, arquivos e controle do console. |
| `crates/host` | Roda uma amostra no PC, sem janela, e salva a imagem. |
| `tools` | Checagens, ligação do título e comparação de imagens. |

Decisões:

- **Nosso código é todo Rust.** RADV continua em C e C++. O código de partida do
  título (`app_crt.cpp`) vem do PS5_Vulkan sem mudanças.
- **Objetos Vulkan** (memória, imagens, descritores) ficam em `ps5-vulkan`, que
  cuida da vida deles. As amostras gravam comandos em blocos `unsafe` pequenos.
- **O kit de interfaces** é o
  [PS5_VKHomebrewUI](https://github.com/mihawk-99/PS5_VKHomebrewUI) traduzido para
  Rust, com os mesmos módulos e nomes. `crates/app/src/ui` desenha as listas dele.
- **A licença** desta pasta é GPL-3.0-or-later, a mesma da camada Vulkan.
- **O título nunca retorna.** Ele pede ao sistema para ser fechado, porque o
  console acusa erro em um título que termina sozinho.

## Controles

O título abre em um menu: os botões direcionais ou o analógico esquerdo escolhem,
Cross abre a amostra e Options sai.

Nas amostras, L1 e R1 trocam de amostra, Circle volta a câmera ao início
e Options volta ao menu. O analógico esquerdo gira a câmera e o direito aproxima ou afasta.
Na `deferred`, na `indirectdraw`, na `texturemipmapgen` e na `pbrtexture`, o
esquerdo anda e o direito olha em volta.

| Amostra | Cross | Square | Triangle |
| --- | --- | --- | --- |
| `starter` | Giro do modelo | Movimento da luz | Só as linhas |
| `gltfloading` | | | Só as linhas |
| `shadowmapping` | Outra cena | Bordas suaves | Mapa de sombras |
| `deferred` | Posições, normais, cores, reflexo | | |
| `bloom` | Brilho | Brilho mais estreito | Brilho mais largo |
| `instancing` | Movimento das pedras | | |
| `multisampling` | Suaviza também o interior | | |
| `texturemipmapgen` | Filtro | Menos desfoque | Mais desfoque |
| `pbrtexture` | Céu | Mais escuro | Mais claro |
| `rayquery` | Para a luz | | |
| `computeparticles` | Ponto segue o analógico esquerdo | | |
| `foundation` | Cor do quadrado | | |
| `uiscreen` | Abre o título escolhido | | Marca como favorito |
| `uioverlay` | Escolhe no menu de pausa | | |
| `imgui` | Usa o item escolhido | Dobra a janela | |
| `uikit` | Depende da tela | Depende da tela | Depende da tela |

As telas do kit (`uiscreen`, `uioverlay` e `uikit`) usam o controle inteiro: L1 e R1
são delas, e Options só volta ao menu depois de um segundo. Circle também volta, quando
a tela não tem o que fechar. Na `uioverlay`, um toque em Options pausa.

Na `uikit`, L1 e R1 trocam de tela, e o touchpad abre um painel que explica a tela e diz
onde está o código dela. Os outros botões são da tela, e ela mostra o que fazem. Os
ajustes feitos na tela de configurações e a última tela aberta ficam salvos em
`ui-settings.bin`, na pasta do título.

As três têm sons e música. O controle vibra nos erros, e na `uikit` e na `uiscreen` a
barra de luz tem a cor da tela. Quem mistura os sons é o kit (`crates/kit/src/audio`), que
também decodifica as músicas em OGG Vorbis. As execuções de teste não têm som e não leem
nem gravam os ajustes.

Na `imgui`, os botões direcionais escolhem um item, Circle volta e L1 e R1 trocam
de janela. As janelas são uma versão pequena da Dear ImGui 1.65, escrita em Rust
(`crates/app/src/gui`): os testes conferem que ela desenha os mesmos triângulos que a
original. A janela de demonstração traz só uma parte da original, e as seções que
faltam dizem isso.

O demo em C++ mostra essas opções em uma janela. Aqui elas ficam nos botões. Na
`foundation`, que só testa a tela e o controle, o analógico esquerdo move o
quadrado.

## Checagens no PC

```bash
python tools/assets.py             # baixa os modelos e os sons, uma vez (numpy e Pillow)
bash tools/check.sh lint
bash tools/check.sh test
bash tools/check.sh host saida     # precisa de um driver Vulkan e das camadas de validação
```

`test` injeta uma falha em cada chamada Vulkan do programa inteiro e confere que
nada vaza. `host` desenha cada amostra sob as camadas de validação, até o momento
da imagem do demo em C++ (`ps5/reference`), e compara as duas. Para ser rápido, ele
desenha só um quadro a cada dez (`brief`), exceto nas `computeparticles`, que a GPU
move. `large` desenha em 4K.

## Gerar o título

Precisa de um checkout do PS5_Vulkan já compilado e do arquivo do RADV:

```bash
bash tools/check.sh release saida
bash tools/link-title.sh saida/libsamples_ps5.a ../../PS5_Vulkan caminho/libvulkan_radeon.ps5.a saida
```

Copie `saida/PPSA99230` para `/data/homebrew` no console.

## Execução de teste no console

Um arquivo `test-run.txt` na pasta do título define a execução:

```text
sample all
reference
```

`sample uikit.aurora` abre a `uikit` em uma tela e segue o roteiro dela, a entrada com que
o original fez as imagens. `all` inclui todas essas telas.

`reference` desenha até o momento da imagem do demo em C++ e salva o quadro. Para
outra duração, use `frames N` e, se quiser a imagem, `screenshot`. O passo de tempo
é fixo e o controle é ignorado, menos Options. **O título fecha sozinho no fim.**

O título grava `test-results.txt` e uma imagem por amostra em `screenshots`, com
metade do tamanho da tela. Compare sem a janela que o demo em C++ desenha à
esquerda (a `imgui` e as telas do kit não têm essa janela, então dispensam `--box`):

```bash
python tools/compare.py bloom.ppm ../ps5/reference/bloom.png --box 15 0 85 100 --tolerance 1
```

Diferenças médias medidas no PS5 em 4K, de 0 a 255:

| Amostra | Diferença |
| --- | --- |
| `starter`, `gltfloading`, `dynamicrendering`, `descriptorindexing` | 0,00 |
| `bloom`, `multisampling`, `meshshader`, `uioverlay` | 0,01 |
| `computeparticles` | 0,03 |
| `uiscreen`, `imgui` | 0,06 |
| `rayquery` | 0,10 |
| `shadowmapping` | 0,11 |
| `indirectdraw`, `texturemipmapgen` | 0,12 |
| `pbrtexture` | 0,14 |
| `instancing` | 0,15 |
| `deferred` | 0,18 |
| `uikit`, nas 21 telas | 0,02 a 0,28 |

As imagens do demo em C++ foram reduzidas com o filtro Lanczos, e `compare.py` usa o
mesmo. Outro filtro muda o granulado fino e parece um erro de desenho.

Na `rayquery`, o demo em C++ mostra a luz do quadro anterior: os dois conjuntos de
descritores leem o mesmo buffer (`uniformBuffers[currentBuffer]` em vez de
`uniformBuffers[i]`, em `setupDescriptors`). A versão em Rust não tem esse atraso, e
por isso a comparação usa um quadro a menos.

As amostras avançadas pedem recursos opcionais da GPU. Sem eles, a amostra sai da
lista e as outras continuam funcionando.

O fluxo de branches está em [docs/GITFLOW.md](docs/GITFLOW.md).
