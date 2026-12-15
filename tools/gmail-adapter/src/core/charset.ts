/** Charset-tolerant TextDecoder factory (Bun's types restrict the label union). */

type DecoderLabel = ConstructorParameters<typeof TextDecoder>[0];

export function decoderFor(charset: string): TextDecoder {
  try {
    return new TextDecoder(charset as DecoderLabel, { fatal: false });
  } catch {
    return new TextDecoder("utf-8", { fatal: false });
  }
}
