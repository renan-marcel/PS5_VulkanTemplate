# 06. Testes e medições

## No PC

| Comando (em `rust/`) | Confere |
| --- | --- |
| `bash tools/check.sh lint` | Formatação e Clippy, para o PC e para o console |
| `bash tools/check.sh test` | Testes de unidade, e uma falha injetada em cada chamada Vulkan do programa |
| `bash tools/check.sh host SAIDA` | Todas as amostras com as camadas de validação e de sincronização, e as imagens contra as referências |
| `bash tools/check.sh release SAIDA` | A biblioteca do título para o console |

São as mesmas quatro partes do CI. Podem rodar ao mesmo tempo, com `CARGO_TARGET_DIR` diferentes.

A comparação de imagens usa três listas em `rust/tools`:

| Lista | Significado |
| --- | --- |
| Referências (`rust/reference`, `ps5/reference`) | A média da diferença não passa de 1 em 255 |
| `areas.txt` | Uma parte da imagem deve ter certo brilho |
| `equal.txt` | Duas variantes devem dar a mesma imagem, em uma área e com uma tolerância |

**Uma referência nova precisa ser olhada por alguém.** Ela não prova a si mesma.

## No console

O título procura um `test-run.txt` na própria pasta. Sem ele, abre o menu. Com ele, roda o teste,
escreve `test-results.txt` e fecha. O arquivo é apagado na leitura, então a abertura seguinte volta
ao menu.

| Objetivo | `test-run.txt` |
| --- | --- |
| Checar cálculos feitos pela GPU | `check` |
| Todas as imagens, com tempos | `sample all`, `reference`, `measure` |
| Comparar aparelhos e técnicas | `sample scenarios`, `benchmark`, `resume`, `console fat 13.60` |
| Abrir e fechar 50 vezes | `sample NOME`, `benchmark 0 10 50` |
| 15 minutos a 60 quadros por segundo | `sample NOME`, `benchmark 0 54000 1` |

Cada linha da segunda coluna separada por vírgula é uma linha do arquivo. O formato completo está em
[rust/README.md](../rust/README.md#execução-de-teste-no-console).

A última linha de `test-results.txt` é o veredito: `ends: status 0`, ou o motivo da falha.

## Ler os benchmarks

```bash
python tools/bench.py benchmarks/*.json              # confere e resume uma execução
python tools/report.py fat=PASTA > comparacao.md     # compara aparelhos
python tools/compare.py A.ppm B.png --tolerance 1    # compara duas imagens
```

- **GPU** é o tempo que a placa trabalhou. É o número para comparar técnicas.
- **Quadro** inclui a espera pela tela. A 59,94 Hz, 16,68 ms é o melhor possível.
- **Primeira criação** lê arquivos e compila pipelines; as seguintes encontram os caches prontos.
- O modelo do console só aparece se uma pessoa o informar. O programa não consegue descobrir.
