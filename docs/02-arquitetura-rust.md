# 02. Arquitetura do título em Rust

## Crates

```text
crates/ps5  ─┐                       ┌─ crates/kit   (interfaces, sem GPU)
             ├─ crates/app (amostras)┤
crates/host ─┘                       └─ ps5-vulkan   (Vulkan seguro, do PS5_Vulkan)
```

| Crate | Papel |
| --- | --- |
| `app` | Todas as amostras, o laço de quadros, as medições e as checagens. `no_std`, sem nada de uma plataforma |
| `kit` | O kit de interfaces. Recebe tempo e controle e devolve listas de desenho |
| `ps5` | A entrada do título: memória, log, arquivos, controle, som e threads do console |
| `host` | O mesmo programa no PC, sem janela, para gerar e conferir imagens |

O que muda entre o PC e o console está no trait `Platform` (`crates/app/src/lib.rs`): log, relógio,
arquivos, controle, som, vibração, luz do controle e threads. Uma amostra nunca sabe onde roda.

## A vida de uma amostra

Cada arquivo de `crates/app/src/samples` declara uma `ENTRY`: nome, página do menu, título,
descrição, controles, o que exige da GPU (`needs`) e a função `create`. A lista fica em `mod.rs`.

O laço de `run.rs` faz, para a amostra aberta:

1. `create`: carrega arquivos, cria imagens, buffers e pipelines.
2. `step`: avança a cena com o controle e o tempo do quadro. Não usa a GPU.
3. `act`: som, vibração e luz. Só roda com uma pessoa jogando, nunca em testes.
4. `prepare`: grava os passes fora da tela (sombras, compute, raios).
5. `draw`: grava o que vai direto na tela.
6. Ao sair, tudo é liberado e o programa confere que nada sobrou.

L1, R1 e Options são do programa: trocam de amostra e abrem o menu. R3 mostra as medições.

## A janela e o menu

`window.rs` desenha sobre a imagem pronta a janela de cada amostra e os quadros por segundo. A amostra só
descreve os ajustes, em `settings`, uma linha para cada um:

```rust
fn settings(&mut self, rows: &mut Rows) {
    rows.switch("Bloom", &mut self.on);
    rows.number("Width", &mut self.width, [0.25, 4.0], 0.25);
}
```

`Rows` também tem `choice` (um nome de uma lista), `pick` (um valor com nome), `action` (um botão) e
`fact` (só leitura). Cada uma diz se mudou. `corner` escolhe o canto da janela. O programa chama
`settings` antes de `step`, e só quando há uma janela: testes com número de quadros não a mostram,
para que as imagens continuem comparáveis.

O menu (`samples/menu.rs` e a pasta `menu`) usa os componentes do kit, como o do título em C++.
`title.rs` guarda o que vale para o título inteiro: o tema, os quadros por segundo e a janela.

## Quadros

- **Dois quadros em voo** (`SLOTS`). O que a CPU escreve por quadro existe em dobro.
- **Uma fila gráfica** recebe desenho, compute e raios.
- **Passo fixo de 1/60 s em testes**, com sementes fixas. O mesmo quadro mostra a mesma cena em
  qualquer GPU, o que permite comparar imagens.
- Imagens de um quadro para o outro trocam de papel com `history.rs`.

## Memória e erros

- `ps5-vulkan` é dona de cada objeto Vulkan e o libera no fim. As amostras gravam comandos em
  blocos `unsafe` pequenos.
- `arena.rs` divide poucas alocações grandes em muitos lugares.
- Erros viram `Result`. No fim, o log diz `ends: status 0` ou o motivo da falha.
- O título nunca retorna de `main`: ele pede ao sistema para ser fechado.
- `watch.rs` percebe quando nada avança e escreve onde cada quadro parou.

## Ray tracing

| Módulo | Papel |
| --- | --- |
| `rays.rs` | Formas e cenas de raios: BLAS por malha e TLAS por cena |
| `crowd.rs` | Cenas que mudam em cada quadro, refeitas ou atualizadas |
| `hybrid.rs` | Imagem comum cuja luz vem de raios que partem do que a câmera vê |
| `signals.rs`, `denoise.rs` | Poucos raios ao acaso por pixel, e o filtro que os limpa |
| `openness.rs`, `reflections.rs`, `radiance.rs` | Oclusão, reflexos e luz rebatida |
| `traced.rs` | Os raios da estação orbital |

Há dois caminhos: **ray query**, em que qualquer shader lança raios, e a **pipeline de ray
tracing**, com shaders próprios. Várias amostras têm os dois, para comparar. Onde a GPU não tem o
recurso, a amostra some do menu e o log diz o que falta.

## Shaders

GLSL em `shaders/glsl`, com o SPIR-V ao lado, os dois versionados. Shaders que usam números ao
acaso devem partir de **inteiros**: o seno de números grandes dá valores diferentes em cada GPU
(veja `shaders/glsl/rust/station/random.glsl`).
