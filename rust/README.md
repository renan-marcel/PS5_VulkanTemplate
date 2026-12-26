# Amostras Vulkan em Rust para PS5

Versão em Rust do demo deste repositório: 55 amostras, com gráficos 3D e interfaces
completas. Ela roda no console com RADV, usa a camada segura
[`ps5-vulkan`](https://github.com/renan-marcel/PS5_Vulkan) e fica toda nesta pasta.

**Versão atual: [1.5.1](https://github.com/renan-marcel/PS5_VulkanTemplate/releases/tag/rust-v1.5.1)**

O título é **PPSA99230**, então convive com o demo em C++ (PPSA99130).

A documentação do repositório inteiro está em [docs/](../docs/README.md), com imagens de cada
amostra no [catálogo](../docs/04-catalogo-de-amostras.md).

## Instalar

1. Baixe `PPSA99230-rust-v1.5.1.zip` na
   [página da versão](https://github.com/renan-marcel/PS5_VulkanTemplate/releases/tag/rust-v1.5.1).
2. Extraia e copie a pasta `PPSA99230` para `/data/homebrew` no console, por FTP em modo
   binário.
3. Abra **Vulkan Rust Samples**. Se o título não aparecer, registre a pasta com o
   carregador de homebrew do seu console.

É preciso um console que rode homebrew. Os testes foram feitos no firmware 13.60.
Atualizar por cima mantém os ajustes, que ficam em `ui-settings.bin`.

## Conteúdo

Todas as amostras já rodaram em um PS5 com firmware 13.60, em 4K, e as imagens foram comparadas
com as feitas no PC. Os controles das mais novas, da `computecloth` em diante, ainda não foram
testados à mão no console.

| Parte | Amostras |
| --- | --- |
| Base | `foundation`: tela e controle. `starter`: modelo 3D com textura, luz e profundidade |
| Animação | `gltfskinning`: um robô que anda, corre e pula, movido pelo esqueleto |
| Reflexos | `planarreflections`, `ssr`, `water` |
| Modelos e materiais | `gltfloading`, `pbrtexture`, `texturemipmapgen`, `parallaxmapping` |
| Luz e sombra | `shadowmapping`, `deferred`, `bloom`, `rayquery`, `ssao`, `shadowmappingcascade`, `volumetriclighting` |
| Entre quadros | `reprojection`: o quadro anterior levado para onde tudo está agora. `temporalupscale`: uma imagem 4K feita de vários quadros menores |
| Tudo junto | `orbitalstation`: um passeio por uma estação, da sala de controle ao convés aberto, com um planeta e milhares de pedras |
| Terreno | `terraintessellation` |
| Muitos objetos | `instancing`, `indirectdraw`, `computeparticles`, `computecloth`, `computecullandlod`, `hizocclusion` |
| Recursos do Vulkan | `multisampling`, `dynamicrendering`, `descriptorindexing`, `meshshader` |
| Laboratório de ray tracing | `rayquery`, em Luz e sombra, e `orbitalstation`, com raios em três das seis qualidades, também aparecem aqui. `raytracingbasic`: um raio por pixel em um triângulo ou em três esferas, sem desenhar geometria. `raytracingmaterials`: barro, metal e luz na mesma malha, escolhidos pela tabela de shaders e por uma lista. `raytracingshadows`: a sombra da mesma lâmpada em cinco técnicas. `raytracingsoftshadows`: uma lâmpada com tamanho, com um a oito raios por pixel. `raytracingreflections`: metal e piso polido em seis técnicas; o modo híbrido só traça onde a tela não tem resposta. `raytracingrefractions`: vidro que desvia, espelha e colore a luz, com reflexão interna total e limite fixo de raios. `raytracingao`: cantos que recebem menos luz ambiente, comparando a SSAO com raios de verdade. `raytracingdynamic`: 256 objetos e um lago com ondas, com a cena dos raios refeita ou atualizada a cada quadro. `raytracingprocedural`: Bolas e ovos sem triângulos, que um shader de interseção acha pela fórmula. `raytracingdenoiser`: Um raio por pixel, limpo com os vizinhos, com os quadros anteriores e com os dois. `raytracinggi`: Uma caixa com uma parede vermelha e outra verde, cuja cor chega a tudo. `pathtracing`: caminhos completos de luz da câmera até uma lâmpada, um por pixel em cada quadro, que se somam até a imagem ficar limpa; ouro, vidro, sombras e luz concentrada pelo vidro saem do mesmo cálculo |
| Testes do hardware | `memorystress`: uma alocação por objeto contra blocos divididos, com limite, falha simulada e procura de vazamentos. `texturecompression`: imagens em BC1, BC3, BC4, BC5, BC6H e BC7 contra os originais. `pipelinecache`: criar as mesmas pipelines do zero, da memória, do armazenamento e sob demanda. `multithreadrecording`: os mesmos desenhos gravados por uma a oito threads. `freezediagnostic`: o diário de cada quadro e o que ele diz quando nada avança. `framepacing`: a mesma animação a 30, 40 e 60 quadros por segundo, e quão regulares eles são. `descriptorbenchmark`: sete formas de dar valores a um desenho e quatro de escolher sua textura. `geometrybenchmark`: os mesmos triângulos feitos por vertex, mesh, tesselação e geometry shader, com trabalho fixo e com escolha do que desenhar |
| Janelas | `imgui`: ajustes sobre uma cena 3D |
| Interfaces | `uiscreen`: tela inicial de um console. `uioverlay`: vida, objetivos, avisos e menu de pausa sobre uma cena 3D. `uikit`: 21 telas completas e a biblioteca de componentes |

As três interfaces têm sons, música, vibração e ajustes. A barra de luz do controle segue
a cor da tela na `uikit` e na `uiscreen`.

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

O título abre em uma tela inicial como a do título em C++: Samples (a lista), Designs (as telas
do kit), Themes (o visual do título, entre trinta) e os botões Settings e Quit. Os botões
direcionais ou o analógico esquerdo escolhem, Cross abre, Circle volta, e Options volta também
ou, na tela inicial, sai. O tema escolhido veste o menu e as janelas das amostras. Em Settings,
**Show FPS** mostra os quadros por segundo no canto de todas as telas, e **Settings window** diz
se as amostras já abrem com a janela. O título guarda essas escolhas em `title-settings.txt`.

A lista tem três páginas: gráficos, testes do hardware e do driver, e laboratório de ray
tracing. L1, R1, esquerda e direita trocam de página. Uma amostra pode aparecer em duas páginas, mas é a mesma, com o mesmo nome nos testes. Uma página sem nenhuma
amostra que a GPU consiga rodar não aparece.

Cada amostra tem uma janela, como no título em C++, com o nome dela, a GPU, a resolução, o tempo
por quadro e os ajustes. Para cima e para baixo escolhem um ajuste; depois, esquerda e direita mudam
o valor, Cross liga, desliga ou executa, e Circle devolve os botões à amostra. O touchpad esconde
ou mostra a janela. Enquanto nenhum ajuste está escolhido, os botões agem direto na amostra, como
na tabela abaixo; para cima e para baixo só agem direto com a janela escondida. A janela fica no
canto de baixo nos testes que enchem a tela de texto, e na `framepacing` e na `texturecompression`
ela começa escondida. As interfaces completas, que usam o controle inteiro, não têm janela.

Nas amostras, L1 e R1 trocam de amostra, Circle volta a câmera ao início
e Options volta ao menu. Apertar o analógico direito (R3) mostra ou esconde as medições: tempo
do quadro, da CPU, das esperas, da GPU e de cada passe, um gráfico dos últimos quadros e a memória.
Sem relógio na GPU, aparece "unavailable" em vez de zero. As interfaces completas ficam com o
controle inteiro e não mostram isso. O analógico esquerdo gira a câmera e o direito aproxima ou afasta.
Na `orbitalstation`, a câmera anda sozinha até um analógico se mover ou Cross ser apertado, e
Circle recomeça o passeio. Triangle passa por seis qualidades, e só a que está em uso ocupa memória:

| Qualidade | Linhas | Sombra do sol | Reflexos | Oclusão | Luz rebatida |
| --- | --- | --- | --- | --- | --- |
| Economy | 1080 | um mapa | não tem | da tela | aproximada |
| Performance | 1080 | três mapas | da tela | da tela | aproximada |
| High | 1440 | três mapas | da tela | da tela | aproximada |
| Balanced with rays | 1260 | um raio por pixel | da tela, e raios onde ela não responde | da tela | aproximada |
| Quality with rays | 1440 | raios, com borda suave | raios, com aspereza | raios | aproximada |
| Extreme with rays | 2160 | raios, com borda suave | raios, com aspereza | raios | raios, com um rebote |

As três últimas precisam de uma GPU que trace raios; sem ela, Triangle passa só pelas três primeiras.
Todos os raios delas saem de shaders de computação (ray query), sem pipeline de ray tracing. O robô
entra na cena dos raios em partes rígidas, uma por osso, e as pedras ficam de fora dela. O ar com
poeira continua lendo um mapa de sombras. Pela página do laboratório de ray tracing, a amostra já
abre na Balanced with rays. Na sala de controle, em 4K em um PS5, a GPU leva 4,2 ms por quadro na
Performance, 6,6 na High, 5,9 na Balanced with rays, 13,0 na Quality with rays e 26,5 na Extreme
with rays, que por isso roda a 30 quadros por segundo e ocupa 1,2 GB.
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
| `temporalupscale` | Vários quadros, um quadro esticado ou 4K real | Tamanho dos quadros | Movimento de cada ponto |
| `orbitalstation` | Abre ou fecha a porta mais próxima | Iluminação | Qualidade; esquerda e direita mostram as imagens internas, baixo e cima tiram e devolvem os efeitos |
| `reprojection` | Quadro anterior deslocado, sem deslocar ou quadro atual | Para o tempo | Movimento de cada ponto |
| `gltfskinning` | Para o tempo | Outro movimento | Mostra os ossos |
| `ssao` | Efeito | Qualidade | Só o efeito |
| `shadowmappingcascade` | Sombras | Quantos mapas | Cor de cada mapa |
| `planarreflections` | Espelho | Resolução do espelho | Mostra o espelho |
| `hizocclusion` | Descarta o que está atrás dos prédios ou não | Mantém a escolha enquanto a câmera anda | Profundidades mais distantes |
| `volumetriclighting` | Liga ou desliga a poeira | Quantidade de poeira | Só a luz do ar |
| `ssr` | Só o céu, espelho plano ou a própria imagem | Passos de cada raio | Onde a imagem tem resposta |
| `terraintessellation` | Tesselação ou malhas fixas | Detalhe | Densidade e arestas |
| `water` | Lança uma bola | Ondas | Mostra as imagens que a água usa; esquerda e direita mudam a resolução |
| `parallaxmapping` | Método | Sombras das pedras | Compara os métodos |
| `rayquery` | Para a luz | | |
| `computecullandlod` | Descarte | Quantas pedras | Cor de cada nível de detalhe |
| `computeparticles` | Ponto segue o analógico esquerdo | | |
| `computecloth` | Pausa | Vento | Recomeça; esquerda e direita mudam a malha |
| `texturecompression` | Mede o tempo da GPU | Outra imagem | Tempos; esquerda e direita mudam o nível, cima e baixo a exposição |
| `geometrybenchmark` | Começa ou cancela | Quantos domos | Tempos. Analógicos: câmera. Círculo: volta a câmera |
| `raytracingbasic` | Triângulo ou três esferas | Resolução dos raios | O que os raios acertam. Analógicos: câmera |
| `raytracingmaterials` | Passa os materiais adiante | Isola um objeto | Número de cada objeto. Analógicos: câmera |
| `raytracingshadows` | Sem sombra, mapa, mapa suave, query ou pipeline | Muda a lâmpada | Só as sombras. Direcional: resolução. Analógicos: câmera |
| `raytracingsoftshadows` | Lâmpada pontual ou com tamanho | Raios por pixel | Tamanho da lâmpada. Direcional: só as sombras. Analógicos: câmera |
| `raytracingreflections` | Céu, espelho plano, tela, query, pipeline ou híbrido | Resolução dos raios | Só os reflexos. Direcional: raios e saltos. Analógicos: câmera |
| `raytracingrefractions` | Esfera e prisma, esfera ou prisma | Vidro, diamante, água ou ar | Superfícies encontradas. Direcional: resolução e limite de raios. Analógicos: câmera |
| `raytracingao` | Nada, tela (SSAO) ou 1, 4 e 16 raios | Distância que escurece | Só a oclusão. Analógicos: câmera |
| `raytracingdynamic` | Para o tempo | Cena nova ou atualizada | O que se move. Direcional: 2, 64 ou 256 objetos. Analógicos: câmera |
| `raytracingprocedural` | Fórmula ou triângulos | Quantas bolas: 64, 512 ou 4096 | Normais. Direcional: resolução. Analógicos: câmera |
| `raytracingdenoiser` | Sombras, cantos escuros ou reflexos | Filtro | Onde o quadro anterior não serviu. Direcional: uma das quatro imagens; passos do filtro. Analógicos: câmera |
| `raytracinggi` | Um ou dois saltos | Um caminho, filtro ou soma de todos os quadros | Só a luz direta ou só a indireta. Direcional: lâmpada; cores das paredes. Analógicos: câmera |
| `pathtracing` | analógicos: câmera; Cross: para e continua; Square: 1, 2, 4 ou 8 rebatidas; Triangle: recomeça; esquerda e direita: bolas ou blocos; Circle: volta a câmera |
| `descriptorbenchmark` | Começa ou cancela | Quantos desenhos | Tempos. Para cima: descritores escritos uma vez ou em cada quadro |
| `framepacing` | Mede as três taxas ou cancela | Atrasos | Tempos. Direcionais: taxa |
| `freezediagnostic` | Ocupa a CPU um pouco além do limite | Limite | Tempos |
| `multithreadrecording` | Começa ou cancela | Quantos desenhos | Tempos |
| `pipelinecache` | Começa ou cancela | Quantas pipelines | Tempos |
| `memorystress` | Começa ou cancela | Limite de memória | Tempos |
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

As três têm sons e música. O controle vibra nos erros e em momentos fortes, e na `uikit` e na `uiscreen` a
barra de luz tem a cor da tela. Quem mistura os sons é o kit (`crates/kit/src/audio`), que
também decodifica as músicas em OGG Vorbis. Vibração e luz podem ser desligadas na tela de
configurações da `uikit`. As execuções de teste não têm som e não leem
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
desenha só um quadro a cada dez (`brief`), exceto nas `computeparticles` e no
`computecloth`, que a GPU move. `large` desenha em 4K.

## Gerar os títulos

Um comando baixa as revisões certas do SDK, do RADV e do PS5_Vulkan, compila tudo e monta
um `.zip` para cada versão, em Rust e em C++. Ele roda no Debian 13, com os pacotes de
`tools/title-packages.txt`, o LLVM 19 na frente do `PATH` e o rustup:

```bash
bash tools/build-title.sh trabalho saida
```

`trabalho` guarda o driver compilado, então as próximas vezes são rápidas. O título em C++ sai
do último commit, porque registra a revisão do próprio código. Para ligar só o título em Rust
a um PS5_Vulkan que você já compilou:

```bash
python tools/assets.py
bash tools/check.sh release saida
bash tools/link-title.sh saida/libsamples_ps5.a ../../PS5_Vulkan \
    ../../PS5_Vulkan/.deps/native/radv-release/lib/libvulkan_radeon.ps5.a saida
```

As revisões usadas na versão publicada estão em [NOTICE.md](NOTICE.md).

Copie `saida/PPSA99230` para `/data/homebrew` no console.

## Publicar uma versão

1. Em uma branch `release/`, mude a versão em `Cargo.toml`, `Cargo.lock`,
   `NOTICE.md` e no `contentVersion` dos dois `param.json` (`rust/sce_sys` e `ps5/sce_sys`), e
   escreva as notas em `docs/versions/<versão>.md`.
2. Depois do merge na `main`, crie nela a tag `rust-v<versão>`. O GitHub compila os dois títulos
   e prepara a versão como **rascunho**.
3. Teste no console os dois `.zip` do rascunho e só então publique. A
   [página do projeto](https://renan-marcel.github.io/PS5_VulkanTemplate/) passa a apontar para
   eles sozinha. O texto e as imagens dela ficam em `site/`.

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

O título apaga o `test-run.txt` ao ler, então a próxima abertura mostra o menu. Para repetir um
teste, envie o arquivo outra vez.

`measure` mede os quadros de uma execução dessas e escreve o resumo no registro: p50, p95,
p99 e o maior valor do quadro inteiro, da CPU, das esperas, da GPU e de cada passe, além da
memória que as amostras alocaram. `overlay` também mostra isso sobre a imagem, que então
não serve para comparação.

`window` mostra a janela da amostra e os quadros por segundo, em uma execução com número de quadros,
e `window TEMA` faz isso com outro tema do kit, como `window candy`. Também não serve para
comparação. As outras telas do menu têm nome para os testes: `menu.samples`, `menu.tests`,
`menu.rays`, `menu.themes` e `menu.settings`.

`watch SEGUNDOS` avisa no registro quando nada avança por esse tempo, com os últimos passos
de cada quadro: gravado, enviado e concluído pela GPU. Com um usuário isso está sempre
ligado, com 2 segundos.

`benchmark` mede em vez de desenhar uma imagem: cria a amostra três vezes e, em cada uma,
desenha 120 quadros de aquecimento e 600 medidos. `benchmark AQUECIMENTO QUADROS REPETIÇÕES`
muda isso. Cada amostra ganha `benchmarks/NOME.json`, com a GPU, os commits, a memória, o tempo
de criação e os tempos de todos os quadros em nanossegundos, e `benchmarks/NOME.csv`, com um
quadro por linha. O que não pôde ser medido fica vazio, e uma amostra que a GPU não consegue
rodar diz o motivo. Os arquivos só são gravados depois da medição. Confira e resuma:

```bash
python tools/bench.py benchmarks/*.json
```

Cada arquivo também diz o que a GPU tem e o que falta nela, a semente (sempre a mesma), o modo
que de fato rodou e, quando a amostra tem isso, os raios, as rebatidas e as amostras por pixel.
Um arquivo é gravado antes da medição com uma falha escrita, então uma queda do título deixa
rastro. O programa não consegue perguntar o modelo do console: `console slim 13.60` (ou `fat` ou
`pro`) anota o que você confirmou, e sem essa linha o campo fica vazio.

### Comparar aparelhos e técnicas

```text
sample scenarios
benchmark
resume
console slim 13.60
```

`sample scenarios` mede a lista de `crates/app/src/scenarios.txt`: os laboratórios, amostras
gráficas, ray query contra pipeline, cena dos raios refeita ou atualizada, sombras, reflexos,
oclusão, luz rebatida, filtros, path tracing e a estação em cinco qualidades. O que a GPU não
consegue rodar fica registrado como omitido. O path tracing usa sempre 64 quadros sem
aquecimento, para dar o tempo até 64 amostras por pixel. `resume` pula o que já tem arquivo,
inclusive de uma falha: envie o mesmo `test-run.txt` outra vez e a execução continua do ponto
seguinte. Se o programa
perder o progresso, ele para com um erro em vez de esperar para sempre.

Junte as pastas `benchmarks` de cada aparelho:

```bash
python tools/report.py slim/benchmarks pro/benchmarks > comparacao.md
```

`fat=PASTA` diz o modelo de uma execução que não tinha a linha `console`.

O relatório separa a primeira criação das seguintes, aponta memória que cresce entre elas e
escreve "não medido" para o que ninguém rodou.

Para as provas longas, escolha uma amostra: `benchmark 0 10 50` abre e fecha 50 vezes, e
`benchmark 0 54000 1` dura 15 minutos a 60 quadros por segundo. As imagens das 41 execuções
do demo original são conferidas à parte, com `sample all` e `reference`.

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

As amostras avançadas pedem recursos opcionais da GPU. Sem eles, a amostra sai da
lista e as outras continuam funcionando.

O fluxo de branches está em [docs/GITFLOW.md](docs/GITFLOW.md).
