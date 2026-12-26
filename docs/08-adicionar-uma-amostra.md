# 08. Adicionar uma amostra

Exemplo para o título em Rust, com o nome `minhaamostra`.

1. **Branch.** Crie `feature/<tema>` a partir da `develop`. Veja o [Gitflow](../rust/docs/GITFLOW.md).
2. **Procure antes de escrever.** `draw.rs`, `gpu.rs`, `shapes.rs`, `geometry.rs`, `rays.rs` e
   `denoise.rs` já resolvem passes, envios, formas, G-buffer, cenas de raios e filtros.
3. **Shaders.** Coloque o GLSL em `shaders/glsl/rust/minhaamostra` e compile ao lado:
   ```bash
   glslangValidator -V --target-env vulkan1.3 cena.frag -o cena.frag.spv
   spirv-val --target-env vulkan1.3 cena.frag.spv
   ```
   Versione os dois. Para números ao acaso, use inteiros, nunca o seno de números grandes.
4. **Código.** Crie `crates/app/src/samples/minhaamostra.rs` com a `ENTRY`, a função `create` e o
   trait `Sample`. Registre o módulo e a entrada em `samples/mod.rs`. `needs` diz o que a GPU
   precisa ter.
5. **Controles.** L1, R1, Options, R3 e o touchpad são do programa. Círculo volta a câmera ao começo.
   Descreva em `settings` os ajustes da [janela](02-arquitetura-rust.md#a-janela-e-o-menu): tudo o que
   um botão muda deve estar nela. `corner` a tira de cima de um texto.
6. **Medições.** Devolva em `passes` um nome único por passe, até 31 no total, e chame `mark` ao
   gravar o fim de cada um.
7. **Variantes.** Uma variante (`minhaamostra.outra`) abre a amostra em outro modo e ganha a própria
   imagem. Uma variante que mostra a mesma coisa por outro caminho vale mais que uma referência:
   compare as duas em `tools/equal.txt`.
8. **Referência.** Desenhe em 4K, **olhe a imagem** e guarde-a com `tools/reference.py`.
9. **Checagens no PC.** `lint`, `test`, `host` e `release`.
10. **Documentos.** README, [catálogo](04-catalogo-de-amostras.md) e a tabela de controles.
11. **Console.** Rode `sample minhaamostra`, `reference` e `measure`, compare a imagem e só então
    diga que funciona no PS5.

Para o título em C++, o caminho está em [AGENTS.md](../AGENTS.md), "Task: add a sample".
