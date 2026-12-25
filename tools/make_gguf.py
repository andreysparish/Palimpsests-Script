"""Make a model file of a given shape whose weights are drawn at random.

It is for two things a model with learned weights is not needed for:

- trying the whole path from an actor through the Palimpsests library and
  llama.cpp, with a real tokenizer;
- timing: how long one pass over a network takes depends on its shape, on
  how its numbers are kept and on the machine, not on what its weights
  are. The numbers here are 16-bit floating point; a file of the same
  shape with smaller numbers is faster, and this says nothing of it.

What such a model writes means nothing. The tokenizer is taken whole from
another GGUF file; llama.cpp keeps files that hold only a tokenizer in its
repository (`models/ggml-vocab-*.gguf`).

    pip install gguf numpy
    python tools/make_gguf.py ggml-vocab-llama-spm.gguf tiny.gguf --layers 2 --dim 64 --heads 4 --ffn 128

The network is of the kind llama.cpp calls `llama`.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("tokenizer", type=Path, help="a GGUF file to take the tokenizer from")
    parser.add_argument("out", type=Path)
    parser.add_argument("--layers", type=int, default=2)
    parser.add_argument("--dim", type=int, default=64)
    parser.add_argument("--heads", type=int, default=4)
    parser.add_argument("--kv-heads", type=int, default=0, help="heads for keys and values; as --heads if not given")
    parser.add_argument("--ffn", type=int, default=128)
    parser.add_argument("--ctx", type=int, default=2048)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    try:
        import gguf
        import numpy as np
    except ImportError:
        print("this needs: pip install gguf numpy")
        return 2
    kv_heads = args.kv_heads or args.heads
    if min(args.layers, args.dim, args.heads, kv_heads, args.ffn, args.ctx) < 1:
        print("every number is at least 1")
        return 2
    if args.dim % args.heads or args.heads % kv_heads or (args.dim // args.heads) % 2:
        print("--dim is a multiple of --heads, --heads of --kv-heads, and a head's width is even")
        return 2
    if not args.tokenizer.is_file():
        print(f"{args.tokenizer}: no such file: the tokenizer is taken from a GGUF file")
        return 2
    if args.seed < 0:
        print("--seed is not below zero")
        return 2
    # By the file itself, not its name: another name for it is the same file.
    if args.out.exists() and args.out.samefile(args.tokenizer):
        print("the file to make is the file the tokenizer is taken from")
        return 2

    reader = gguf.GGUFReader(args.tokenizer)
    # The weights are kept in a file as they are drawn, not in memory until the end.
    writer = gguf.GGUFWriter(args.out, "llama", use_temp_file=True)
    words = 0
    for name, field in reader.fields.items():
        if not name.startswith("tokenizer."):
            continue
        kind = field.types[0]
        inner = field.types[-1] if kind == gguf.GGUFValueType.ARRAY else None
        value = field.contents()
        if name == "tokenizer.ggml.tokens":
            words = len(value)
        writer.add_key_value(name, value, kind, sub_type=inner)
    if not words:
        print(f"{args.tokenizer}: no tokenizer in it")
        return 2

    writer.add_name(f"random weights, {args.layers} layers of {args.dim}")
    writer.add_context_length(args.ctx)
    writer.add_embedding_length(args.dim)
    writer.add_block_count(args.layers)
    writer.add_feed_forward_length(args.ffn)
    writer.add_head_count(args.heads)
    writer.add_head_count_kv(kv_heads)
    writer.add_layer_norm_rms_eps(1e-5)
    writer.add_rope_dimension_count(args.dim // args.heads)
    writer.add_vocab_size(words)
    writer.add_file_type(gguf.LlamaFileType.MOSTLY_F16)

    rng = np.random.default_rng(args.seed)
    count = 0

    def matrix(name: str, rows: int, columns: int) -> None:
        nonlocal count
        values = rng.standard_normal((rows, columns), dtype=np.float32)
        values *= 0.02
        writer.add_tensor(name, values.astype(np.float16))
        count += rows * columns

    def ones(name: str) -> None:
        writer.add_tensor(name, np.ones(args.dim, dtype=np.float32))

    narrow = args.dim // args.heads * kv_heads
    matrix("token_embd.weight", words, args.dim)
    for layer in range(args.layers):
        at = f"blk.{layer}"
        ones(f"{at}.attn_norm.weight")
        matrix(f"{at}.attn_q.weight", args.dim, args.dim)
        matrix(f"{at}.attn_k.weight", narrow, args.dim)
        matrix(f"{at}.attn_v.weight", narrow, args.dim)
        matrix(f"{at}.attn_output.weight", args.dim, args.dim)
        ones(f"{at}.ffn_norm.weight")
        matrix(f"{at}.ffn_gate.weight", args.ffn, args.dim)
        matrix(f"{at}.ffn_down.weight", args.dim, args.ffn)
        matrix(f"{at}.ffn_up.weight", args.ffn, args.dim)
    ones("output_norm.weight")
    matrix("output.weight", words, args.dim)

    writer.write_header_to_file()
    writer.write_kv_data_to_file()
    writer.write_tensors_to_file()
    writer.close()
    size = args.out.stat().st_size
    print(f"{args.out}: {count:,} weights drawn at random, {words} tokens, {size / 1e6:.1f} MB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
