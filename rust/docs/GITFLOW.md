# Gitflow deste fork

| Branch | Uso |
| --- | --- |
| `main` | Estado publicado. Nunca recebe commits diretos. |
| `develop` | Integração do trabalho ainda não lançado. |
| `feature/<tema>` | Nasce de `develop` e volta para ela por pull request. |
| `release/<versão>` | Estabiliza uma versão. Entra em `main` e `develop` e recebe uma tag. |
| `hotfix/<tema>` | Correção urgente. Nasce de `main` e entra em `main` e `develop`. |

Regras:

- Cada etapa do plano tem uma branch e um pull request.
- O dono do fork aprova cada merge.
- O CI precisa passar, e o que depende do console precisa ter sido visto no console.
- O remoto `upstream` (`mihawk-99/PS5_VulkanTemplate`) serve só para leitura. Nada
  é enviado a ele sem um pedido do dono do fork.
