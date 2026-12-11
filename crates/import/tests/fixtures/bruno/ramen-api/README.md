# Ramen API Bruno Collection :ramen:

A [Bruno](https://www.usebruno.com/) collection for trying the REST API and GraphQL of [Ramen API](https://github.com/yusukebe/ramen-api).

**powered by [Ramen API](https://github.com/yusukebe/ramen-api)**

## Requests

### REST API

| Name | Request |
| --- | --- |
| Get Shops | `GET /shops?page=1&perPage=3` |
| Get Shops by Prefecture | `GET /shops?prefecture=神奈川県` |
| Get Shop | `GET /shops/{{shopId}}` |
| Get Author | `GET /authors/{{authorId}}` |
| Get Shop (Not Found) | `GET /shops/foo` (404) |

### GraphQL

| Name | Query |
| --- | --- |
| shop | `shop(id: $id)` |
| shops | `shops(first: $first, after: $after)` |
| shops (last, before) | `shops(last: $last, before: $before)` |
| author | `author(id: $id)` |

Each request has assertions for the status code and main fields.

## Usage

### Bruno App

1. Clone this repository.
2. Open Bruno and select **Open Collection**, then choose this directory.
3. Select the `production` environment in the top-right corner.
4. Send any request.

You can change `shopId` and `authorId` in [`environments/production.bru`](environments/production.bru).

### Bruno CLI

```sh
npx @usebruno/cli run -r --env production
```

## Credits

- [Ramen API](https://github.com/yusukebe/ramen-api) by [Yusuke Wada](https://github.com/yusukebe)
- The information of Ramen shops and photos provided by Ramen API is distributed under the [Creative Commons copyright license CC/BY](https://creativecommons.org/licenses/by-sa/4.0/legalcode).

## License

MIT
