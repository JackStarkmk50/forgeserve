# Connect a client

ForgeServe exposes an authenticated, OpenAI-compatible chat-completions endpoint on the loopback address selected when the service starts. These examples use the default address, `http://127.0.0.1:9931/v1`.

Before connecting, start ForgeServe with an API key, then set the values below to that key and to the model identifier returned by `forgeserve model list`.

## curl

```sh
curl http://127.0.0.1:9931/v1/chat/completions \
  -H "Authorization: Bearer $FORGESERVE_API_KEY" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "<registered-model-id>",
    "messages": [{"role": "user", "content": "Hello"}]
  }'
```

## Python

```python
import os

from openai import OpenAI

client = OpenAI(
    base_url="http://127.0.0.1:9931/v1",
    api_key=os.environ["FORGESERVE_API_KEY"],
)

completion = client.chat.completions.create(
    model="<registered-model-id>",
    messages=[{"role": "user", "content": "Hello"}],
)

print(completion.choices[0].message.content)
```

## JavaScript or TypeScript

```ts
import OpenAI from "openai";

const client = new OpenAI({
  baseURL: "http://127.0.0.1:9931/v1",
  apiKey: process.env.FORGESERVE_API_KEY,
});

const completion = await client.chat.completions.create({
  model: "<registered-model-id>",
  messages: [{ role: "user", content: "Hello" }],
});

console.log(completion.choices[0]?.message?.content);
```

Keep the gateway key out of browser-delivered code and source control. ForgeServe currently serves only loopback addresses, so these settings are intended for applications running on the same machine.
