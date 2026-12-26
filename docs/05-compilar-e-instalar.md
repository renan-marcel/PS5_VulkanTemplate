# 05. Compilar e instalar

## Só instalar

1. Baixe os `.zip` da [última versão](https://github.com/renan-marcel/PS5_VulkanTemplate/releases/latest).
2. Extraia a pasta `PPSA99230` (Rust) ou `PPSA99130` (C++).
3. Copie a pasta para `/data/homebrew` no console, por FTP.
4. Abra o título na tela inicial do PS5. **Ele deve mostrar o menu.**

O console precisa já aceitar homebrew. Este repositório não ensina a preparar isso.

## Navegar

<img src="../rust/screenshots/menu.jpg" width="640" alt="A tela inicial do título em Rust no console, com o tema Candy">

<img src="../rust/screenshots/window.jpg" width="640" alt="A estação orbital no console, com a janela de ajustes e os quadros por segundo">

| Botão | No menu | Em uma amostra |
| --- | --- | --- |
| Para cima e para baixo | Escolhe | Escolhe um ajuste na janela da amostra |
| Esquerda e direita | Outro cartão, ou outra página da lista | Muda o ajuste escolhido; sem nenhum, depende da amostra |
| Cross | Abre | Liga ou executa o ajuste escolhido; sem nenhum, depende da amostra |
| Circle | Volta | Devolve os botões à amostra; sem ajuste escolhido, volta a câmera |
| Touchpad | | Esconde ou mostra a janela |
| Analógicos | O esquerdo escolhe | Câmera, na maioria delas |
| L1 e R1 | Troca de página | Amostra anterior e seguinte |
| R3 | | Mostra ou esconde as medições |
| Options | Volta; na tela inicial, sai do título | Volta ao menu |

Para ver os quadros por segundo o tempo todo, ligue **Show FPS** em Settings, na tela inicial, ou na
janela de qualquer amostra. No título em C++, a opção fica na janela de cada amostra e vale para
todas elas.

Esses são os controles do título em Rust. Nas telas do kit, segure Options para voltar.

## Compilar tudo

Em um Debian 13, com os pacotes de `rust/tools/title-packages.txt`, LLVM 19 e rustup:

```bash
cd rust
bash tools/build-title.sh trabalho saida
```

O comando baixa as revisões certas do SDK, do RADV e do PS5_Vulkan e gera um `.zip` por título. A
primeira vez demora, por causa do driver; `trabalho` guarda o resultado para as próximas.

## Compilar só o título em Rust

Com o PS5_Vulkan já compilado ao lado deste repositório:

```bash
cd rust
python tools/assets.py                      # modelos, texturas e sons, uma vez
bash tools/check.sh release saida
bash tools/link-title.sh saida/libsamples_ps5.a ../../PS5_Vulkan \
    ../../PS5_Vulkan/.deps/native/radv-release/lib/libvulkan_radeon.ps5.a saida
```

A versão do Rust está em `rust/rust-toolchain.toml`.

## Compilar só o título em C++

```bash
ps5/tools/bootstrap.sh     # uma vez: baixa e compila as dependências ao lado
ps5/tools/build.sh
ps5/tools/deploy.sh        # envia por FTP o que mudou
```

O endereço do console fica no `.env` do PS5_Vulkan, que o Git ignora. Nunca o escreva em um arquivo
versionado.
