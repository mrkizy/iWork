import type { Message } from "./model";

// 历史从最新一页往前读。反向追加，不移动旧行，-1 始终是首页最后一条，非负行号留给实时消息。
export class HistoryIndex {
  private readonly newestFirst: Message[] = [];
  private readonly ordinals = new Map<string, number>();

  prepend(page: readonly Message[]) {
    for (let i = page.length - 1; i >= 0; i--) {
      const message = page[i];
      if (!this.ordinals.has(message.id)) {
        this.ordinals.set(message.id, -this.newestFirst.push(message));
      }
    }
  }

  get size() {
    return this.newestFirst.length;
  }

  ordinal(id: string) {
    return this.ordinals.get(id);
  }

  idAt(index: number): string | undefined {
    return this.newestFirst[this.size - 1 - index]?.id;
  }

  get(id: string): Message | undefined {
    const position = this.ordinal(id);
    return position === undefined ? undefined : this.newestFirst[-1 - position];
  }
}
