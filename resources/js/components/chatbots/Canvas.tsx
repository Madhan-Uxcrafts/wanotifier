import '@xyflow/react/dist/style.css';
import {
    Background,
    type Connection,
    Controls,
    type Edge,
    type EdgeChangeset,
    Handle,
    type Node,
    type NodeChangeset,
    type NodeProps,
    Position,
    ReactFlow,
    type ReactFlowInstance,
    useUpdateNodeInternals,
} from '@xyflow/react';
import { memo, useEffect, useRef, useState } from 'react';

import {
    type Flow,
    type FlowTrigger,
    type Issue,
    type Step,
    connect,
    describe,
    describeTrigger,
    outputLabel,
    outputs,
    removeSteps,
    stepName,
} from '@/types/chatbots';

/** The ID of the node that stands for what starts the bot. Steps can't have it, as their keys are lowercase. */
export const START = 'START';

/** How wide a step is, as `w-56` says. */
const WIDTH = 224;

type StepNode = Node<{ step: Step; name: string; issues: string[]; current: boolean }, 'step'>;
type StartNode = Node<{ trigger: FlowTrigger; issues: string[] }, 'start'>;
type AnyNode = StepNode | StartNode;

const nodeTypes = { step: memo(StepBox), start: memo(StartBox) };

/** Shows the steps and how they are connected. Dragging, connecting and deleting change the flow. */
export function Canvas({
    flow,
    issues,
    selected,
    current,
    onSelect,
    onChange,
}: {
    flow: Flow;
    issues: Issue[];
    selected: string | null;
    /** The step that the test chat is at. */
    current: string | null;
    onSelect: (id: string | null) => void;
    onChange: (flow: Flow) => void;
}) {
    const [nodes, setNodes] = useState<AnyNode[]>(() => nodesOf({ flow, issues, selected, current }));
    const [edges, setEdges] = useState<Edge[]>(() => edgesOf(flow));
    const canvas = useRef<HTMLDivElement>(null);
    const view = useRef<ReactFlowInstance<AnyNode> | null>(null);

    // A step that was just added, or chosen from the list of problems, may be out of sight...
    useEffect(() => {
        const position =
            selected === START ? flow.trigger_position : flow.steps.find((step) => step.key === selected)?.position;
        const area = canvas.current?.getBoundingClientRect();
        if (!position || !area || !view.current) {
            return;
        }
        const from = view.current.flowToScreenPosition(position);
        const to = view.current.flowToScreenPosition({ x: position.x + WIDTH, y: position.y + 100 });
        if (from.x < area.left || from.y < area.top || to.x > area.right || to.y > area.bottom) {
            void view.current.setCenter(position.x + WIDTH / 2, position.y + 80, {
                zoom: view.current.getZoom(),
                duration: 200,
            });
        }
        // Only choosing a step moves the view, never dragging one...
    }, [selected]);

    // React Flow measures its nodes and keeps that in them, so they are updated instead of made anew...
    useEffect(() => {
        setNodes((known) => nodesOf({ flow, issues, selected, current }, known));
    }, [flow, issues, selected, current]);

    useEffect(() => {
        setEdges((known) => {
            const chosen = new Set(known.filter((edge) => edge.selected).map((edge) => edge.id));

            return edgesOf(flow).map((edge) => ({ ...edge, selected: chosen.has(edge.id) }));
        });
    }, [flow]);

    function changeNodes(changes: NodeChangeset<AnyNode>) {
        setNodes((known) => changes.applyTo(known));

        // One drag is one change to undo, so only where it ends counts. Arrow keys end at once...
        const moved = new Map(
            changes
                .getByType('position')
                .flatMap((change) =>
                    !change.dragging && change.position ? [[change.id, change.position] as const] : [],
                ),
        );
        const isElsewhere = (id: string, from: { x: number; y: number }) => {
            const to = moved.get(id);

            return to !== undefined && (to.x !== from.x || to.y !== from.y);
        };
        if (
            isElsewhere(START, flow.trigger_position) ||
            flow.steps.some((step) => isElsewhere(step.key, step.position))
        ) {
            onChange({
                ...flow,
                trigger_position: moved.get(START) ?? flow.trigger_position,
                steps: flow.steps.map((step) => ({ ...step, position: moved.get(step.key) ?? step.position })),
            });
        }

        const select = changes.getByType('select').find((change) => change.selected);
        if (select) {
            onSelect(select.id);
        }
    }

    function join({ source, sourceHandle, target }: Connection) {
        onChange(connect(flow, source === START ? null : source, sourceHandle ?? 'next', target));
    }

    function remove({ nodes: gone, edges: cut }: { nodes: AnyNode[]; edges: Edge[] }) {
        const shorter = cut.reduce(
            (result, edge) =>
                connect(result, edge.source === START ? null : edge.source, edge.sourceHandle ?? 'next', null),
            flow,
        );
        onChange(
            removeSteps(
                shorter,
                gone.map((node) => node.id),
            ),
        );
        if (gone.some((node) => node.id === selected)) {
            onSelect(null);
        }
    }

    return (
        <div ref={canvas} className="size-full">
            <ReactFlow<AnyNode>
                onInit={(instance) => {
                    view.current = instance;
                }}
                nodes={nodes}
                edges={edges}
                nodeTypes={nodeTypes}
                onNodesChange={changeNodes}
                onEdgesChange={(changes: EdgeChangeset) => setEdges((known) => changes.applyTo(known))}
                onConnect={join}
                onDelete={remove}
                onPaneClick={() => onSelect(null)}
                deleteKeyCode={['Delete', 'Backspace']}
                multiSelectionKeyCode={null}
                selectionKeyCode={null}
                forceColorMode="light"
                connectionRadius={40}
                minZoom={0.2}
                maxZoom={1.5}
                fitView
                fitViewOptions={{ maxZoom: 1, padding: '24px' }}
                aria-label="Steps of the chatbot"
            >
                <Background />
                <Controls showInteractive={false} />
            </ReactFlow>
        </div>
    );
}

function nodesOf(
    {
        flow,
        issues,
        selected,
        current,
    }: { flow: Flow; issues: Issue[]; selected: string | null; current: string | null },
    known: AnyNode[] = [],
): AnyNode[] {
    const previous = new Map(known.map((node) => [node.id, node]));
    const messagesFor = (key: string | null) =>
        issues.filter((issue) => issue.step === key).map((issue) => issue.message);

    return [
        {
            ...(previous.get(START) as StartNode | undefined),
            id: START,
            type: 'start',
            position: flow.trigger_position,
            deletable: false,
            selected: selected === START,
            ariaLabel: 'What starts the bot',
            data: { trigger: flow.trigger, issues: messagesFor(null) },
        } satisfies StartNode,
        ...flow.steps.map(
            (step) =>
                ({
                    ...(previous.get(step.key) as StepNode | undefined),
                    id: step.key,
                    type: 'step',
                    position: step.position,
                    selected: selected === step.key,
                    ariaLabel: stepName(flow, step.key),
                    data: {
                        step,
                        name: stepName(flow, step.key),
                        issues: messagesFor(step.key),
                        current: current === step.key,
                    },
                }) satisfies StepNode,
        ),
    ];
}

function edgesOf(flow: Flow): Edge[] {
    const start: Edge[] = flow.start
        ? [{ id: START, source: START, sourceHandle: 'next', target: flow.start, ariaLabel: 'Start' }]
        : [];

    return [
        ...start,
        ...flow.steps.flatMap((step) =>
            Object.entries(step.paths).map(([name, target]) => ({
                id: `${step.key}|${name}`,
                source: step.key,
                sourceHandle: name,
                target,
                ariaLabel: `${stepName(flow, step.key)}, ${outputLabel(step, name)}, to ${stepName(flow, target)}`,
            })),
        ),
    ];
}

function StepBox({ id, data, selected }: NodeProps<StepNode>) {
    const { step, name, issues, current } = data;
    const ways = outputs(step.action);
    const names = ways.map((way) => way.name).join('|');
    const updateInternals = useUpdateNodeInternals();

    // Paths start at the outputs, which move when a question gets another button...
    useEffect(() => updateInternals(id), [id, names, updateInternals]);

    return (
        <Box title={name} issues={issues} selected={selected} current={current}>
            <Handle type="target" position={Position.Left} className="!size-3 !bg-slate-400" />
            <p className="line-clamp-2 px-3 py-2 text-xs break-words text-slate-600">{describe(step.action)}</p>
            {ways.length > 0 && (
                <ul className="border-t border-slate-100 py-1">
                    {ways.map((way) => (
                        <Way key={way.name} name={way.name} label={way.label} connected={way.name in step.paths} />
                    ))}
                </ul>
            )}
        </Box>
    );
}

function StartBox({ data, selected }: NodeProps<StartNode>) {
    return (
        <Box title="Start" issues={data.issues} selected={selected} current={false} accent>
            <p className="line-clamp-3 px-3 py-2 text-xs break-words text-slate-600">{describeTrigger(data.trigger)}</p>
            <ul className="border-t border-slate-100 py-1">
                <Way name="next" label="First step" connected />
            </ul>
        </Box>
    );
}

function Way({ name, label, connected }: { name: string; label: string; connected: boolean }) {
    return (
        <li className={`relative py-1 pr-4 pl-3 text-right text-xs ${connected ? 'text-slate-700' : 'text-slate-400'}`}>
            <p className="truncate">{label}</p>
            <Handle type="source" id={name} position={Position.Right} className="!size-3 !bg-emerald-500" />
        </li>
    );
}

function Box({
    title,
    issues,
    selected,
    current,
    accent = false,
    children,
}: {
    title: string;
    issues: string[];
    selected: boolean;
    current: boolean;
    accent?: boolean;
    children: React.ReactNode;
}) {
    const border = selected
        ? 'border-emerald-500 ring-2 ring-emerald-500/30'
        : issues.length > 0
          ? 'border-rose-400'
          : 'border-slate-300';

    return (
        <div
            className={`w-56 rounded-lg border bg-white shadow-xs ${border} ${current ? 'outline-3 outline-sky-400' : ''}`}
        >
            <p
                className={`flex items-center justify-between gap-2 rounded-t-lg px-3 py-1.5 text-xs font-semibold ${accent ? 'bg-emerald-50 text-emerald-900' : 'bg-slate-50 text-slate-900'}`}
            >
                <span className="truncate">{title}</span>
                {issues.length > 0 && (
                    <span
                        role="img"
                        title={issues.join('\n')}
                        aria-label={`To fix: ${issues.join(' ')}`}
                        className="shrink-0 rounded-full bg-rose-600 px-1.5 text-white"
                    >
                        !
                    </span>
                )}
            </p>
            {children}
        </div>
    );
}
