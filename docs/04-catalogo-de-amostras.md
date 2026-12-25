# 04. Catálogo de amostras

Tudo o que o título em Rust mostra. Os nomes são os que o `test-run.txt` usa, e cada um leva ao
código. Os controles estão na tabela de [rust/README.md](../rust/README.md#controles).

As imagens das amostras novas são quadros de um PS5 Fat. As das outras são do título em C++, que
desenha a mesma cena.

## Gráficos novos

| Imagem | Amostra | O que mostra |
| --- | --- | --- |
| <img src="../rust/screenshots/computecullandlod.jpg" width="220" alt="Culling and detail"> | [`computecullandlod`](../rust/crates/app/src/samples/computecullandlod.rs)<br>Culling and detail | Até 250 mil pedras: a GPU escolhe quais desenhar e com quanto detalhe |
| <img src="../rust/screenshots/parallaxmapping.jpg" width="220" alt="Parallax mapping"> | [`parallaxmapping`](../rust/crates/app/src/samples/parallaxmapping.rs)<br>Parallax mapping | Pedras que saltam de uma parede plana, em quatro métodos |
| <img src="../rust/screenshots/planarreflections.jpg" width="220" alt="Planar reflections"> | [`planarreflections`](../rust/crates/app/src/samples/planarreflections.rs)<br>Planar reflections | Um piso de metal que espelha a cena, desenhada de novo por baixo |
| <img src="../rust/screenshots/water.jpg" width="220" alt="Water"> | [`water`](../rust/crates/app/src/samples/water.rs)<br>Water | Um lago com ondas, reflexo, refração e espuma |
| <img src="../rust/screenshots/terraintessellation.jpg" width="220" alt="Terrain"> | [`terraintessellation`](../rust/crates/app/src/samples/terraintessellation.rs)<br>Terrain | Montanhas com a quantidade de triângulos que a tela pede |
| <img src="../rust/screenshots/ssr.jpg" width="220" alt="Screen space reflections"> | [`ssr`](../rust/crates/app/src/samples/ssr.rs)<br>Screen space reflections | Metal que espelha o que a imagem já mostra |
| <img src="../rust/screenshots/hizocclusion.jpg" width="220" alt="Occlusion culling"> | [`hizocclusion`](../rust/crates/app/src/samples/hizocclusion.rs)<br>Occlusion culling | Uma cidade em que a GPU deixa de desenhar o que está atrás dos prédios |
| <img src="../rust/screenshots/volumetriclighting.jpg" width="220" alt="Light in the air"> | [`volumetriclighting`](../rust/crates/app/src/samples/volumetriclighting.rs)<br>Light in the air | Poeira no ar que revela a luz das janelas |
| <img src="../rust/screenshots/reprojection.jpg" width="220" alt="Motion and history"> | [`reprojection`](../rust/crates/app/src/samples/reprojection.rs)<br>Motion and history | O quadro anterior levado para onde cada coisa está agora |
| <img src="../rust/screenshots/temporalupscale.jpg" width="220" alt="Temporal upscaling"> | [`temporalupscale`](../rust/crates/app/src/samples/temporalupscale.rs)<br>Temporal upscaling | Uma imagem 4K montada com quadros menores ao longo do tempo |
| <img src="../rust/screenshots/orbitalstation.jpg" width="220" alt="Orbital station"> | [`orbitalstation`](../rust/crates/app/src/samples/orbitalstation.rs)<br>Orbital station | Um passeio que junta os efeitos das outras, em seis qualidades, três com raios |
| <img src="../rust/screenshots/gltfskinning.jpg" width="220" alt="glTF skinning"> | [`gltfskinning`](../rust/crates/app/src/samples/gltfskinning.rs)<br>glTF skinning | Um robô movido pelo esqueleto: para, anda, corre e pula |
| <img src="../rust/screenshots/ssao.jpg" width="220" alt="Ambient occlusion"> | [`ssao`](../rust/crates/app/src/samples/ssao.rs)<br>Ambient occlusion | Cantos mais escuros, achados pela profundidade da imagem |
| <img src="../rust/screenshots/shadowmappingcascade.jpg" width="220" alt="Cascaded shadows"> | [`shadowmappingcascade`](../rust/crates/app/src/samples/shadowmappingcascade.rs)<br>Cascaded shadows | Quatro mapas de sombra, finos perto e largos longe |
| <img src="../rust/screenshots/computecloth.jpg" width="220" alt="Cloth"> | [`computecloth`](../rust/crates/app/src/samples/computecloth.rs)<br>Cloth | Uma bandeira movida pela GPU, com vento e uma bola |

## Ray tracing

| Imagem | Amostra | O que mostra |
| --- | --- | --- |
| <img src="../rust/screenshots/raytracingbasic.jpg" width="220" alt="First rays"> | [`raytracingbasic`](../rust/crates/app/src/samples/raytracingbasic.rs)<br>First rays | Um raio por pixel, sem desenhar nenhum triângulo |
| <img src="../rust/screenshots/raytracingmaterials.jpg" width="220" alt="Materials for rays"> | [`raytracingmaterials`](../rust/crates/app/src/samples/raytracingmaterials.rs)<br>Materials for rays | Argila, ouro e luz na mesma malha, por shader ou por dados |
| <img src="../rust/screenshots/raytracingshadows.jpg" width="220" alt="Shadows from rays"> | [`raytracingshadows`](../rust/crates/app/src/samples/raytracingshadows.rs)<br>Shadows from rays | A mesma lâmpada com mapa de sombras e com raios |
| <img src="../rust/screenshots/raytracingsoftshadows.jpg" width="220" alt="Soft shadows from rays"> | [`raytracingsoftshadows`](../rust/crates/app/src/samples/raytracingsoftshadows.rs)<br>Soft shadows from rays | Uma lâmpada com tamanho, e de um a oito raios até ela |
| <img src="../rust/screenshots/raytracingreflections.jpg" width="220" alt="Reflections from rays"> | [`raytracingreflections`](../rust/crates/app/src/samples/raytracingreflections.rs)<br>Reflections from rays | Espelhos que mostram também o que está fora da imagem |
| <img src="../rust/screenshots/raytracingrefractions.jpg" width="220" alt="Light through glass"> | [`raytracingrefractions`](../rust/crates/app/src/samples/raytracingrefractions.rs)<br>Light through glass | Vidro que curva, espelha e tinge a luz |
| <img src="../rust/screenshots/raytracingao.jpg" width="220" alt="Dark corners from rays"> | [`raytracingao`](../rust/crates/app/src/samples/raytracingao.rs)<br>Dark corners from rays | Cantos escuros pela imagem, ou com um a dezesseis raios |
| <img src="../rust/screenshots/raytracingdynamic.jpg" width="220" alt="Moving scenes for rays"> | [`raytracingdynamic`](../rust/crates/app/src/samples/raytracingdynamic.rs)<br>Moving scenes for rays | Até 256 objetos em movimento, com a cena refeita ou atualizada a cada quadro |
| <img src="../rust/screenshots/raytracingprocedural.jpg" width="220" alt="Balls without triangles"> | [`raytracingprocedural`](../rust/crates/app/src/samples/raytracingprocedural.rs)<br>Balls without triangles | Até 4096 bolas achadas por fórmula, ou feitas de triângulos |
| <img src="../rust/screenshots/raytracingdenoiser.jpg" width="220" alt="Clean light from one ray"> | [`raytracingdenoiser`](../rust/crates/app/src/samples/raytracingdenoiser.rs)<br>Clean light from one ray | Um raio por pixel, limpo com pixels vizinhos e quadros anteriores |
| <img src="../rust/screenshots/raytracinggi.jpg" width="220" alt="Light that bounces"> | [`raytracinggi`](../rust/crates/app/src/samples/raytracinggi.rs)<br>Light that bounces | Luz que chega depois de bater em uma ou duas superfícies |
| <img src="../rust/screenshots/pathtracing.jpg" width="220" alt="Paths of light"> | [`pathtracing`](../rust/crates/app/src/samples/pathtracing.rs)<br>Paths of light | Caminhos completos de luz, somados até a imagem ficar limpa |

## Testes do hardware

| Imagem | Amostra | O que mostra |
| --- | --- | --- |
| <img src="../rust/screenshots/memorystress.jpg" width="220" alt="Memory stress"> | [`memorystress`](../rust/crates/app/src/samples/memorystress.rs)<br>Memory stress | Uma alocação por objeto contra blocos divididos |
| <img src="../rust/screenshots/texturecompression.jpg" width="220" alt="Texture compression"> | [`texturecompression`](../rust/crates/app/src/samples/texturecompression.rs)<br>Texture compression | Formatos BC contra os originais: tamanho, erro e tempo |
| <img src="../rust/screenshots/pipelinecache.jpg" width="220" alt="Pipeline cache"> | [`pipelinecache`](../rust/crates/app/src/samples/pipelinecache.rs)<br>Pipeline cache | Pipelines criadas do zero, da memória e do armazenamento |
| <img src="../rust/screenshots/multithreadrecording.jpg" width="220" alt="Recording on many threads"> | [`multithreadrecording`](../rust/crates/app/src/samples/multithreadrecording.rs)<br>Recording on many threads | Os mesmos desenhos gravados por uma a oito threads |
| <img src="../rust/screenshots/freezediagnostic.jpg" width="220" alt="Freeze diagnostic"> | [`freezediagnostic`](../rust/crates/app/src/samples/freezediagnostic.rs)<br>Freeze diagnostic | O diário de cada quadro, e o que ele diz quando nada avança |
| <img src="../rust/screenshots/framepacing.jpg" width="220" alt="Frame pacing"> | [`framepacing`](../rust/crates/app/src/samples/framepacing.rs)<br>Frame pacing | 30, 40 e 60 quadros por segundo, e quão regulares são |
| <img src="../rust/screenshots/descriptorbenchmark.jpg" width="220" alt="Descriptors"> | [`descriptorbenchmark`](../rust/crates/app/src/samples/descriptorbenchmark.rs)<br>Descriptors | Sete formas de dar valores a um desenho, e quatro de escolher a textura |
| <img src="../rust/screenshots/geometrybenchmark.jpg" width="220" alt="Geometry"> | [`geometrybenchmark`](../rust/crates/app/src/samples/geometrybenchmark.rs)<br>Geometry | Os mesmos triângulos por vertex, mesh, tesselação e geometry shader |

## As que o título em C++ também tem

| Imagem | Amostra | O que mostra |
| --- | --- | --- |
| <img src="../ps5/screenshots/starter.jpg" width="220" alt="Starter"> | [`starter`](../rust/crates/app/src/samples/starter.rs)<br>Starter | Um modelo glTF com textura e luz: o ponto de partida de um título |
| <img src="../ps5/screenshots/gltfloading.jpg" width="220" alt="glTF model loading"> | [`gltfloading`](../rust/crates/app/src/samples/gltfloading.rs)<br>glTF model loading | Uma cena glTF com malhas, materiais, texturas e árvore de nós |
| <img src="../ps5/screenshots/shadowmapping.jpg" width="220" alt="Shadow mapping"> | [`shadowmapping`](../rust/crates/app/src/samples/shadowmapping.rs)<br>Shadow mapping | Mapa de profundidade visto da luz, filtrado em sombras suaves |
| <img src="../ps5/screenshots/deferred.jpg" width="220" alt="Deferred shading"> | [`deferred`](../rust/crates/app/src/samples/deferred.rs)<br>Deferred shading | Posições, normais e cores em vários alvos, e as luzes em um só passe |
| <img src="../ps5/screenshots/bloom.jpg" width="220" alt="Bloom"> | [`bloom`](../rust/crates/app/src/samples/bloom.rs)<br>Bloom | Partes claras borradas em dois passes e somadas de volta |
| <img src="../ps5/screenshots/instancing.jpg" width="220" alt="Instancing"> | [`instancing`](../rust/crates/app/src/samples/instancing.rs)<br>Instancing | Milhares de pedras em um só desenho |
| <img src="../ps5/screenshots/indirectdraw.jpg" width="220" alt="Indirect drawing"> | [`indirectdraw`](../rust/crates/app/src/samples/indirectdraw.rs)<br>Indirect drawing | Desenhos que a GPU lê de um buffer |
| <img src="../ps5/screenshots/multisampling.jpg" width="220" alt="Multisampling"> | [`multisampling`](../rust/crates/app/src/samples/multisampling.rs)<br>Multisampling | Bordas lisas com várias amostras por pixel |
| <img src="../ps5/screenshots/texturemipmapgen.jpg" width="220" alt="Mipmaps made at run time"> | [`texturemipmapgen`](../rust/crates/app/src/samples/texturemipmapgen.rs)<br>Mipmaps made at run time | Cópias menores de uma textura feitas na hora |
| <img src="../ps5/screenshots/pbrtexture.jpg" width="220" alt="Physically based rendering"> | [`pbrtexture`](../rust/crates/app/src/samples/pbrtexture.rs)<br>Physically based rendering | Metal e rugosidade iluminados por um céu fotografado |
| <img src="../ps5/screenshots/dynamicrendering.jpg" width="220" alt="Dynamic rendering"> | [`dynamicrendering`](../rust/crates/app/src/samples/dynamicrendering.rs)<br>Dynamic rendering | Desenho sem objetos de render pass |
| <img src="../ps5/screenshots/computeparticles.jpg" width="220" alt="Compute particles"> | [`computeparticles`](../rust/crates/app/src/samples/computeparticles.rs)<br>Compute particles | Partículas movidas por um compute shader |
| <img src="../ps5/screenshots/descriptorindexing.jpg" width="220" alt="Bindless textures"> | [`descriptorindexing`](../rust/crates/app/src/samples/descriptorindexing.rs)<br>Bindless textures | Uma lista de texturas escolhida dentro do shader |
| <img src="../ps5/screenshots/meshshader.jpg" width="220" alt="Mesh shader"> | [`meshshader`](../rust/crates/app/src/samples/meshshader.rs)<br>Mesh shader | Geometria criada por task e mesh shaders |
| <img src="../ps5/screenshots/rayquery.jpg" width="220" alt="Ray queries"> | [`rayquery`](../rust/crates/app/src/samples/rayquery.rs)<br>Ray queries | Sombras por raios lançados no fragment shader |

## Interfaces

| Amostra | O que mostra |
| --- | --- |
| [`uiscreen`](../rust/crates/app/src/samples/uiscreen.rs) | Uma tela do kit de interfaces |
| [`uioverlay`](../rust/crates/app/src/samples/uioverlay.rs) | O kit sobre uma cena 3D, que as placas borram |
| [`imgui`](../rust/crates/app/src/samples/imgui.rs) | Janelas de ajuste, como as do Dear ImGui |
| [`uikit`](../rust/crates/app/src/samples/uikit.rs) | As 21 telas completas do kit |

As telas do kit têm imagens no [README principal](../README.md#the-designs).

## Fora do uso comum

`foundation` abre só a tela e o controle, sem nenhum shader. Serve para achar a causa quando nada
mais funciona.
