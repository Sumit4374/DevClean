import { useEffect, useState } from "react";
export function useDebounce(value: string, delay = 180) {
  const [delayed, setDelayed] = useState(value);
  useEffect(() => {
    const timeout = setTimeout(() => setDelayed(value), delay);
    return () => clearTimeout(timeout);
  }, [value, delay]);
  return delayed;
}
