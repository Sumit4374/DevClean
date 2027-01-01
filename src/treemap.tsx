import { useEffect, useRef, useLayoutEffect } from "react";
import { init, use as registerCharts } from "echarts/core";
import { TreemapChart } from "echarts/charts";
import { CanvasRenderer } from "echarts/renderers";
import { TooltipComponent } from "echarts/components";
import { useWorkspace } from "./state";
import { bytes, type Entry } from "./model";
registerCharts([TreemapChart, CanvasRenderer, TooltipComponent]);
export default function Treemap({
  items,
  open,
  allocated,
}: {
  items: Entry[];
  open: (id: number) => void;
  allocated?: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const units = useWorkspace((s) => s.config.settings.units);
  const instance = useRef<ReturnType<typeof init> | null>(null);
  const actions = useRef({ items, open });
  useLayoutEffect(() => {
    actions.current = { items, open };
  }, [items, open]);
  useEffect(() => {
    const chart = init(ref.current!, undefined, { renderer: "canvas" });
    instance.current = chart;
    chart.on("click", (event) => {
      const item = actions.current.items.find(
        (n) => String(n.id) === (event.data as { id?: string })?.id,
      );
      if (item?.directory) actions.current.open(item.id);
    });
    const resize = new ResizeObserver(() => chart.resize());
    resize.observe(ref.current!);
    return () => {
      resize.disconnect();
      chart.dispose();
      instance.current = null;
    };
  }, []);
  useEffect(() => {
    const chart = instance.current!;
    const values = items
      .filter((n) => n.size.allocated > 0)
      .sort((a, b) => b.size.allocated - a.size.allocated);
    const data = values.slice(0, 150).map((n) => ({
      name: n.name,
      value: n.size.allocated,
      id: String(n.id),
    }));
    const other =
      (allocated ?? values.reduce((sum, n) => sum + n.size.allocated, 0)) -
      data.reduce((sum, n) => sum + n.value, 0);
    if (other > 0)
      data.push({
        name: "Other",
        value: other,
        id: "other",
      });
    chart.setOption({
      tooltip: {
        renderMode: "richText",
        formatter: (p: { name: string; value: number }) =>
          p.name + " · " + bytes(p.value, units),
      },
      series: [
        {
          type: "treemap",
          data,
          roam: false,
          nodeClick: false,
          breadcrumb: { show: false },
          label: {
            color: "#fff",
            fontSize: 12,
            formatter: (p: { name: string; value: number }) =>
              p.name + "\n" + bytes(p.value, units),
          },
          left: 0,
          top: 0,
          width: "100%",
          height: "100%",
          itemStyle: { gapWidth: 3, borderColor: "transparent" },
          color: [
            "#187861",
            "#2d6f81",
            "#345585",
            "#584f8a",
            "#466d63",
            "#4d5c71",
          ],
        },
      ],
    });
  }, [items, allocated, units]);
  return (
    <div
      ref={ref}
      role="img"
      aria-label="Allocated storage treemap"
      className="treemap"
    />
  );
}
