// Chess pieces: the "cburnett" set by Colin M.L. Burnett (see assets/pieces/LICENSE.md).
import type { Color, Kind } from "./rules";

const files = import.meta.glob("../assets/pieces/*.svg", { eager: true, query: "?url", import: "default" }) as Record<string, string>;
const src = (c: Color, k: Kind) => files[`../assets/pieces/${c}${k.toUpperCase()}.svg`];

export function PieceSvg({ c, k, className = "" }: { c: Color; k: Kind; className?: string }) {
  return <img className={`pc ${c} ${className}`} src={src(c, k)} alt="" draggable={false} />;
}
