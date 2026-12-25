# 05. Compilar e instalar

## Só instalar

1. Baixe os `.zip` da [última versão](https://github.com/renan-marcel/PS5_VulkanTemplate/releases/latest).
2. Extraia a pasta `PPSA99230` (Rust) ou `PPSA99130` (C++).
3. Copie a pasta para `/data/homebrew` no console, por FTP.
4. Abra o título na tela inicial do PS5. **Ele deve mostrar o menu.**

O console precisa já aceitar homebrew. Este repositório não ensina a preparar isso.

## Navegar

<img src="../rust/screenshots/menu.jpg" width="640" alt="O menu do título em Rust no console">

| Botão | No menu | Em uma amostra |
| --- | --- | --- |
| Para cima e para baixo, ou analógico esquerdo | Escolhe | O analógico esquerdo gira a câmera, na maioria delas |
| Esquerda e direita | Troca de página: gráficos, testes e ray tracing | Depende da amostra |
| Cross | Abre | Depende da amostra |
| L1 e R1 | Troca de página | Amostra anterior e seguinte |
| R3 | | Mostra ou esconde as medições |
| Options | Sai do título | Volta ao menu |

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
