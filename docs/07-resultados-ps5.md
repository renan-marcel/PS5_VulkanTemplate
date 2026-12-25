# 07. Resultados no PS5

Medido em 25/12/2026 em um **PS5 Fat, firmware 13.60**, com o RADV do PS5_Vulkan e a tela em
3840 x 2160 a 59,94 Hz. **PS5 Slim e Pro não foram medidos.**

## Veredito

| Prova | Resultado |
| --- | --- |
| Todas as amostras e variantes | 257 execuções, todas terminaram bem |
| Imagens contra as referências | 248 de 249 dentro de 1 em 255. A `terraintessellation.density` difere 1,74, nas linhas finas da malha |
| Variantes que devem dar a mesma imagem | 53 de 53 pares |
| Checagens de cálculo (`check`) | 18 de 18 |
| Cenários de comparação | 67 cenários, três medições cada, nenhuma falha |
| Abrir e fechar 50 vezes a `orbitalstation.extreme` | Memória igual do começo ao fim, em bytes |
| 15 minutos na Balanced with rays (54.000 quadros) | GPU: 5,88 ms na mediana e 6,30 no pior quadro. Nenhum quadro passou de 18,2 ms |

## Estação orbital

A meta das qualidades é 60 quadros por segundo, e 30 na Extreme. Tempos na sala de controle, em 4K:

| Qualidade | GPU (ms) | Quadros por segundo | Memória (MB) |
| --- | --- | --- | --- |
| Performance | 4,22 | 59,9 | 471 |
| High | 6,56 | 59,9 | 583 |
| Balanced with rays | 5,87 | 59,9 | 569 |
| Quality with rays | 12,99 | 59,9 | 820 |
| Extreme with rays | 26,58 | 30,0 | 1238 |

## Técnicas comparadas

Cada tabela muda só a técnica. O número inclui o resto da cena.

### Sombras

| Cenário | GPU (ms) | O que rodou |
| --- | --- | --- |
| `raytracingshadows.none` | 1,42 | no shadows; rays_per_pixel = 0 |
| `raytracingshadows.map` | 1,48 | a shadow map; rays_per_pixel = 0 |
| `raytracingshadows.soft` | 1,65 | a soft shadow map; rays_per_pixel = 0 |
| `raytracingshadows.query` | 1,57 | ray queries; rays_per_pixel = 1 |
| `raytracingshadows` | 1,56 | a ray tracing pipeline; rays_per_pixel = 1 |
| `raytracingsoftshadows.eight` | 1,97 | 8 rays; rays_per_pixel = 8 |

### Reflexos

| Cenário | GPU (ms) | O que rodou |
| --- | --- | --- |
| `raytracingreflections.sky` | 1,41 | the sky alone; bounces = 0; lines = 540; rays_per_pixel = 0 |
| `raytracingreflections.flat` | 1,56 | a flat mirror; bounces = 0; lines = 540; rays_per_pixel = 0 |
| `raytracingreflections.picture` | 2,06 | the picture; bounces = 0; lines = 540; rays_per_pixel = 0 |
| `raytracingreflections.gaps` | 2,15 | the picture, then rays; bounces = 1; lines = 540; rays_per_pixel = 1 |
| `raytracingreflections` | 1,79 | a ray tracing pipeline; bounces = 1; lines = 540; rays_per_pixel = 1 |
| `raytracingreflections.most` | 2,34 | a ray tracing pipeline; bounces = 3; lines = 540; rays_per_pixel = 8 |

### Cantos escuros

| Cenário | GPU (ms) | O que rodou |
| --- | --- | --- |
| `raytracingao.none` | 1,83 | nothing; rays_per_pixel = 0 |
| `raytracingao.picture` | 3,31 | the picture; rays_per_pixel = 0 |
| `raytracingao.one` | 2,52 | 1 ray; rays_per_pixel = 1 |
| `raytracingao` | 2,63 | 4 rays; rays_per_pixel = 4 |
| `raytracingao.sixteen` | 3,05 | 16 rays; rays_per_pixel = 16 |

Nesta cena, até dezesseis raios por pixel custam menos que a técnica sobre a imagem.

### Cena dos raios, refeita ou atualizada

| Cenário | GPU (ms) | O que rodou |
| --- | --- | --- |
| `raytracingdynamic.two` | 1,44 | new scenes; objects = 2 |
| `raytracingdynamic.twoupdate` | 1,28 | updates; objects = 2 |
| `raytracingdynamic` | 1,73 | new scenes; objects = 64 |
| `raytracingdynamic.update` | 1,56 | updates; objects = 64 |
| `raytracingdynamic.many` | 1,95 | new scenes; objects = 256 |
| `raytracingdynamic.manyupdate` | 1,85 | updates; objects = 256 |

## Todas as amostras

Mediana do tempo da GPU na variante padrão. Todas mantiveram os 59,94 quadros por segundo da tela.

### Gráficos

| Amostra | GPU por quadro (ms) | Memória (MB) |
| --- | --- | --- |
| `starter` | 0,13 | 63 |
| `gltfloading` | 0,18 | 114 |
| `shadowmapping` | 0,40 | 51 |
| `deferred` | 1,35 | 165 |
| `bloom` | 0,54 | 69 |
| `instancing` | 1,40 | 49 |
| `indirectdraw` | 1,61 | 52 |
| `computecullandlod` | 0,63 | 64 |
| `multisampling` | 0,75 | 670 |
| `texturemipmapgen` | 0,31 | 47 |
| `pbrtexture` | 0,49 | 92 |
| `parallaxmapping` | 0,86 | 52 |
| `planarreflections` | 0,64 | 162 |
| `water` | 1,79 | 102 |
| `terraintessellation` | 1,86 | 55 |
| `ssr` | 4,06 | 360 |
| `hizocclusion` | 1,29 | 66 |
| `volumetriclighting` | 2,47 | 210 |
| `reprojection` | 1,50 | 327 |
| `temporalupscale` | 2,02 | 266 |
| `orbitalstation` | 4,01 | 471 |
| `gltfskinning` | 0,39 | 61 |
| `ssao` | 6,12 | 189 |
| `shadowmappingcascade` | 1,55 | 127 |
| `dynamicrendering` | 0,14 | 63 |
| `computeparticles` | 1,30 | 57 |
| `computecloth` | 0,93 | 61 |
| `descriptorindexing` | 0,14 | 42 |
| `meshshader` | 0,15 | 41 |
| `rayquery` | 1,62 | 44 |
| `foundation` | 0,19 | 41 |
| `uiscreen` | 1,92 | 69 |
| `uioverlay` | 0,77 | 164 |
| `imgui` | 0,18 | 43 |
| `uikit` | 1,96 | 69 |

### Ray tracing

| Amostra | GPU por quadro (ms) | Memória (MB) |
| --- | --- | --- |
| `raytracingbasic` | 0,43 | 64 |
| `raytracingmaterials` | 0,85 | 64 |
| `raytracingshadows` | 1,56 | 113 |
| `raytracingsoftshadows` | 1,80 | 80 |
| `raytracingreflections` | 1,75 | 271 |
| `raytracingrefractions` | 0,81 | 65 |
| `raytracingao` | 2,61 | 96 |
| `raytracingdynamic` | 1,69 | 66 |
| `raytracingprocedural` | 0,77 | 66 |
| `raytracingdenoiser` | 2,94 | 246 |
| `raytracinggi` | 3,36 | 145 |
| `pathtracing` | 1,89 | 61 |

### Testes do hardware

O tempo é o de mostrar a página. As medições de cada teste aparecem nela.

| Amostra | GPU por quadro (ms) | Memória (MB) |
| --- | --- | --- |
| `memorystress` | 0,14 | 44 |
| `texturecompression` | 0,17 | 52 |
| `pipelinecache` | 0,30 | 44 |
| `multithreadrecording` | 0,21 | 52 |
| `freezediagnostic` | 0,14 | 44 |
| `framepacing` | 0,14 | 44 |
| `descriptorbenchmark` | 0,19 | 52 |
| `geometrybenchmark` | 0,17 | 54 |

## Repetir

Os comandos estão em [06. Testes e medições](06-testes-e-medicoes.md). Os tempos mudam um pouco de
uma execução para outra.
