# 09. Problemas conhecidos

## Sintomas e causas

| Sintoma | Causa e solução |
| --- | --- |
| O título abre, roda amostras sozinho e fecha, sem mostrar o menu | Há um `test-run.txt` na pasta do título. O título em Rust não o apagava até a versão `rust-v1.0.0`. Apague o arquivo por FTP, ou atualize o título |
| Uma amostra não aparece no menu | A GPU não tem um recurso que ela exige. O log diz qual |
| Trocar de amostra a deixa mais lenta na primeira vez | Os pipelines estão sendo compilados. Eles ficam guardados para as próximas vezes |
| A imagem de um PC difere da do PS5 | Compare com `tools/compare.py`. Até 1 em 255 de média é esperado entre GPUs |
| A Extreme with rays roda a 30 quadros por segundo | É a meta dela. Em um PS5 Fat a GPU leva 26,6 ms por quadro |

## Limites atuais

- PS5 Slim e PS5 Pro nunca foram medidos.
- Os títulos só foram testados no firmware 13.60. O PS5_PayloadSDK v1.7.2 acrescenta os firmwares
  14.23, 14.40 e 14.42 para payloads. Os títulos não usam essa tabela e não foram testados em 14.x.
- Os controles das amostras mais novas, da `computecloth` em diante, só passaram por testes
  automáticos. Ninguém os testou à mão no console.
- `terraintessellation.density` difere 1,74 em 255 da referência no PS5. São as linhas finas da malha.
- `water`, `ssr` e `hizocclusion` não têm sombras. Na `hizocclusion` a câmera pode entrar nos prédios.
- `raytracingrefractions`: o vidro não projeta sombra nem cáusticas.
- `raytracingreflections` mostra os reflexos sem filtro; o filtro está na `raytracingdenoiser`.
- Reflexos filtrados deixam um rastro curto nas bordas de objetos em movimento.
- O descriptor heap aparece como indisponível na `descriptorbenchmark`: a biblioteca Vulkan usada
  ainda não o conhece.
- Falta de memória da GPU encerra o programa, com o motivo no log.
