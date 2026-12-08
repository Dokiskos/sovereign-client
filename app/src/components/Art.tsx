import { useEffect, useState } from "react";
import { artSrc, type Game } from "../api";

/** Hero image over the accent-tinted fallback gradient; a broken card falls back to the hero, then the gradient. */
export function Hero({ game, thumb }: { game: Game; thumb?: boolean }) {
  const [broken, setBroken] = useState<string[]>([]);
  const src = [thumb ? game.art.card : null, game.art.hero].map(artSrc).find((s) => s && !broken.includes(s));
  return (
    <div className="art-fallback">
      {src && (
        <img className="art-hero" src={src} alt="" loading="lazy" decoding="async" onError={() => setBroken((b) => [...b, src])} />
      )}
    </div>
  );
}

/** Logo image, or the game's name in bold when there is no usable logo. */
export function Logo({ game, className }: { game: Game; className: string }) {
  const src = artSrc(game.art.logo);
  const [broken, setBroken] = useState<string | null>(null);
  return src && src !== broken ? (
    <img className={className} src={src} alt={game.name} onError={() => setBroken(src)} />
  ) : (
    // Titles are not Turkish text: lang="en" keeps the uppercase "i" as "I", not "İ".
    <span className={`${className} text-logo`} lang="en">
      {game.name}
    </span>
  );
}

/**
 * The selected game's art, blurred behind the whole window. The newest layer fades in over the
 * previous one, which is dropped once covered; "" is a plain layer for games without art.
 */
export function Ambient({ src }: { src: string }) {
  const [layers, setLayers] = useState([src]);
  if (layers[layers.length - 1] !== src) setLayers([layers[layers.length - 1], src]);
  useEffect(() => {
    if (layers.length < 2) return;
    const t = setTimeout(() => setLayers((l) => l.slice(-1)), 400); // matches the CSS fade
    return () => clearTimeout(t);
  }, [layers]);
  return (
    <div className="ambient" aria-hidden>
      {layers.map((s) => (s ? <img key={s} src={s} alt="" decoding="async" /> : <div key="" className="ambient-none" />))}
    </div>
  );
}
