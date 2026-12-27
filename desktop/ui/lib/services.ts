// The AI services with a name here. Any other that speaks OpenAI's API works by its address.
// `suggested` are small and fast models, the first choice first. The ones of Groq come from its
// documentation. The others were tried with a dictation that corrects itself.
export const SERVICES = [
  {
    id: "openai",
    name: "OpenAI",
    address: "https://api.openai.com/v1",
    suggested: ["gpt-6-luna", "gpt-4.1-mini", "gpt-6.1-terra"],
  },
  {
    id: "anthropic",
    name: "Anthropic",
    address: "https://api.anthropic.com/v1",
    suggested: ["claude-haiku-5-5", "claude-sonnet-5-6"],
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    address: "https://openrouter.ai/api/v1",
    suggested: [
      "anthropic/claude-haiku-5.5",
      "openai/gpt-6-luna",
      "mistralai/mistral-5-flash",
    ],
  },
  {
    id: "groq",
    name: "Groq",
    address: "https://api.groq.com/openai/v1",
    suggested: ["openai/gpt-oss-20b", "llama-3.3-70b-versatile"],
  },
  {
    id: "ollama",
    name: "Ollama",
    address: "http://localhost:11434/v1",
    suggested: ["gemma3:4b"],
  },
  {
    id: "lmstudio",
    name: "LM Studio",
    address: "http://localhost:1234/v1",
    suggested: ["qwen3-4b"],
  },
] as const;

export type ServiceId = (typeof SERVICES)[number]["id"];

const NOT_CHAT =
  /(^|[-/:_.])(whisper|tts|transcribe|embed|embedding|embeddings|image|audio|realtime|live|moderation|dall|sora|rerank|guard|orpheus|babbage|davinci|batch|tee)([-/:_.\d]|$)/i;

// The services list every model they have, and many do not answer a text with a text.
export const canChat = (model: string) => !NOT_CHAT.test(model);

const bare = (address: string) => address.trim().replace(/\/+$/, "");

export function serviceAt(address: string) {
  return SERVICES.find((service) => service.address === bare(address));
}

// Nothing leaves the computer, and there is usually no key.
export function isOnThisComputer(address: string): boolean {
  try {
    const { hostname } = new URL(address);
    return (
      hostname === "localhost" ||
      hostname === "[::1]" ||
      hostname.startsWith("127.")
    );
  } catch {
    return false;
  }
}

export function isSetUp({
  address,
  model,
}: {
  address: string;
  model: string;
}) {
  return address.trim() !== "" && model.trim() !== "";
}
