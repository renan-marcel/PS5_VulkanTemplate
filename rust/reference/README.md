# Imagens de referência das amostras novas

Cada uma foi desenhada no PC pelo `llvmpipe` (Mesa), em 3840x2160 e reduzida a 480x270, com as
camadas de validação ligadas. O PC e o PS5 têm GPUs, compiladores de shader e filtros
diferentes, então a imagem do console é comparada com uma que ele não produziu.

Uma referência só entra aqui depois de um teste que não depende dela: contas feitas na CPU nos
testes de unidade, ou duas execuções que precisam dar a mesma imagem (`tools/equal.txt`).

Para refazer uma, depois de mudar a cena de propósito:

```bash
host NOME SAIDA large && python tools/reference.py SAIDA/screenshots/NOME.ppm
```
