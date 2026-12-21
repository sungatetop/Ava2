/** SSE 单帧（event 名 + data 行数组；多行 data 由消费方按 \n 拼接）。 */
export interface SseFrame {
  event: string;
  data: string[];
  id?: string;
}

/**
 * 增量 SSE 解析器：push 文本块 → 返回其中完整帧。
 * 规范处理：\r\n 归一、`:` 注释行（keep-alive）跳过、字段值前导空格剥离、
 * 无 data 的纯 event 帧跳过（避免把 keep-alive 当事件投递）。
 */
export class SseParser {
  private buf = '';
  private cur: { event: string; data: string[]; id?: string } = { event: '', data: [] };

  push(chunk: string): SseFrame[] {
    this.buf += chunk;
    const out: SseFrame[] = [];
    let nl: number;
    while ((nl = this.buf.indexOf('\n')) !== -1) {
      let line = this.buf.slice(0, nl);
      this.buf = this.buf.slice(nl + 1);
      if (line.endsWith('\r')) line = line.slice(0, -1);
      if (line === '') {
        if (this.cur.data.length > 0 || this.cur.event !== '') {
          if (this.cur.data.length > 0) out.push(this.takeFrame());
          this.cur = { event: '', data: [] };
        }
        continue;
      }
      if (line.startsWith(':')) continue;
      const colon = line.indexOf(':');
      const field = colon === -1 ? line : line.slice(0, colon);
      let value = colon === -1 ? '' : line.slice(colon + 1);
      if (value.startsWith(' ')) value = value.slice(1);
      switch (field) {
        case 'event':
          this.cur.event = value;
          break;
        case 'data':
          this.cur.data.push(value);
          break;
        case 'id':
          this.cur.id = value;
          break;
        default:
          break; // retry 等未知字段忽略
      }
    }
    return out;
  }

  private takeFrame(): SseFrame {
    const f: SseFrame = { event: this.cur.event || 'message', data: this.cur.data };
    if (this.cur.id !== undefined) f.id = this.cur.id;
    return f;
  }
}
