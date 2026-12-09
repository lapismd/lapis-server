import type { CallToolResult } from "@modelcontextprotocol/client";

export type McpAppKind = "notes" | "tasks";

const vault = "3a65a94f-b875-4143-b1f5-a6a32d861092";
const available = [
  "get",
  "plan",
  "deadline",
  "inbox",
  "complete",
  "inspect",
].map((name) => `tasks_${name}`);

function reply(value: object, meta?: Record<string, unknown>): CallToolResult {
  const body = { outcome: { status: "ok", value } };
  return {
    content: [{ type: "text", text: JSON.stringify(body) }],
    structuredContent: body,
    ...(meta ? { _meta: meta } : {}),
  };
}

function fail(code = "INVALID_REQUEST"): CallToolResult {
  const body = {
    outcome: { status: "error", error: { code, effect: "not_started" } },
  };
  return {
    content: [{ type: "text", text: code }],
    structuredContent: body,
    isError: true,
  };
}

export function noteFixture() {
  const args = { vault_id: vault, path: "Projects/Team Offsite.md" };
  let revision = 1;
  function note() {
    return reply({
      kind: "note",
      path: args.path,
      version: String(revision),
      text: `# Team offsite

The design and engineering teams will meet on **Thursday, 10 December** at the Shoreditch studio.

## Morning agenda

| Time | Session |
| --- | --- |
| 09:30 | Coffee and arrivals |
| 10:00 | Review the prototype |
| 11:15 | Breakout discussions |

Bring one question you want the team to answer before the next release.

## Logistics

| Time | Session | Owner | Location | Notes |
| --- | --- | --- | --- | --- |
| 09:30 | Coffee and arrivals | Facilities | Ground floor kitchen | Doors open at 09:15 for early arrivals |
| 10:00 | Review the prototype | Design | Studio one | Bring a laptop and charger for the walkthrough |
| 11:15 | Breakout discussions | Everyone | Studios one to three | Groups are posted on the wall by the entrance |

\`\`\`ts
export function summariseOffsite(decisions: readonly string[], owners: ReadonlyMap<string, string>): string {
  return decisions.map((decision) => \`\${decision}: \${owners.get(decision) ?? "unassigned"}\`).join("; ");
}
\`\`\`

Reference: https://example.com/team/offsite/2026/december/studio-access-and-travel-arrangements-for-the-whole-team

${Array.from(
  { length: 6 },
  (_, index) =>
    `### Workstream ${index + 1}\n\nCapture the decision, the owner and the follow-up date, then link the supporting note so the whole team can find the reasoning later without a meeting.`,
).join("\n\n")}${
        revision > 1 ? "\n\n> Latest update: The studio opens at 09:15." : ""
      }`,
    });
  }
  return {
    args,
    result: note(),
    call(name: string, input: Record<string, unknown>) {
      if (
        name !== "read_note" ||
        input.vault_id !== vault ||
        input.path !== args.path
      )
        return fail();
      revision++;
      return note();
    },
  };
}

type Plan = { date: string; at: string; time?: string; duration?: string };
type Task = {
  id: string;
  title: string;
  version: number;
  status: "open" | "completed";
  plan: Plan | null;
  deadline: string | null;
  inbox: boolean;
  tracking?: { type: "duration"; target: string };
  checklist?: { text: string; checked: boolean }[];
  comments?: { id: string; at: string; text: string }[];
};

const longNotes = Array.from(
  { length: 8 },
  (_, index) =>
    `Workstream ${index + 1}: capture the decision, the owner and the follow-up date, then link the supporting note so the whole team can find the reasoning later without a meeting.`,
).join("\n\n");

export function taskFixture() {
  const localDate = (date: Date) =>
    new Intl.DateTimeFormat("sv-SE", {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
    }).format(date);
  const now = new Date();
  const today = localDate(now);
  now.setDate(now.getDate() - 1);
  const yesterday = localDate(now);
  const tasks: Task[] = [
    {
      id: "retro",
      title:
        "Write up the offsite retrospective, including decisions, owners and follow-up dates for every workstream",
      version: 1,
      status: "open",
      plan: { date: today, at: "afternoon" },
      deadline: null,
      inbox: false,
      checklist: Array.from({ length: 12 }, (_, index) => ({
        text: `Collect retrospective input from workstream ${index + 1}`,
        checked: index < 3,
      })),
      comments: Array.from({ length: 6 }, (_, index) => ({
        id: `retro-comment-${index + 1}`,
        at: new Date(Date.now() - (index + 1) * 3_600_000).toISOString(),
        text: `Comment ${index + 1}: the follow-up dates for this workstream still need an owner before we can publish the write-up to the wider team.`,
      })),
    },
    {
      id: "agenda",
      title: "Review the offsite agenda",
      version: 1,
      status: "open",
      plan: { date: yesterday, at: "anytime" },
      deadline: null,
      inbox: false,
    },
    {
      id: "prototype",
      title: "Practice the prototype walkthrough",
      version: 1,
      status: "open",
      plan: { date: today, at: "anytime" },
      deadline: today,
      checklist: [
        { text: "Review the demo outline", checked: true },
        { text: "Rehearse the walkthrough", checked: false },
        { text: "Check the meeting room setup", checked: false },
      ],
      inbox: false,
      tracking: { type: "duration", target: "30m" },
    },
    {
      id: "studio",
      title: "Confirm access to the studio",
      version: 1,
      status: "open",
      plan: { date: today, at: "morning" },
      deadline: today,
      inbox: true,
    },
    ...[
      "Book the offsite catering",
      "Send the travel details to the team",
      "Print the workshop handouts",
      "Test the projector and video call setup",
      "Collect dietary requirements",
      "Confirm the evening dinner reservation",
      "Prepare the opening remarks",
      "Share the offsite photos afterwards",
    ].map(
      (title, index): Task => ({
        id: `extra-${index + 1}`,
        title,
        version: 1,
        status: "open",
        plan: { date: today, at: index % 2 ? "evening" : "anytime" },
        deadline: null,
        inbox: false,
      }),
    ),
  ];
  const receipts = new Map<unknown, object>();
  const pathFor = (task: Task) => `Tasks/${task.id}.md`;
  function list() {
    return reply(
      {
        truncated: false,
        items: tasks.map((task) => ({
          kind: "task",
          documentId: task.id,
          documentPath: pathFor(task),
          title: task.title,
          status: task.status,
          deadline: task.deadline,
          planDate: task.plan?.date,
          planKind: task.plan?.at,
          planTime: task.plan?.time,
          checklistTotal: task.checklist?.length ?? 0,
          checklistCompleted:
            task.checklist?.filter((item) => item.checked).length ?? 0,
        })),
      },
      { "io.lapismd/availableTools": available },
    );
  }
  return {
    args: { vault_id: vault, limit: 50 },
    result: list(),
    call(name: string, input: Record<string, unknown>) {
      if (input.vault_id !== vault) return fail();
      if (name === "tasks_list") return list();
      if (name === "tasks_inspect")
        return reply({ operation: receipts.get(input.request_id) ?? null });
      const task = tasks.find((entry) => pathFor(entry) === input.path);
      if (!task) return fail("NOT_FOUND");
      if (name === "tasks_get") {
        return reply({
          snapshot: { path: pathFor(task), version: String(task.version) },
          task: {
            id: task.id,
            path: pathFor(task),
            title: task.title,
            kind: "task",
            tags: [],
            body:
              task.id === "prototype"
                ? "Rehearse the demo in the studio."
                : task.id === "retro"
                  ? longNotes
                  : task.id === "agenda"
                    ? longNotes.split("\n\n").slice(0, 3).join("\n\n")
                    : "",
            checklist:
              task.checklist?.map((item, position) => ({
                ...item,
                position,
                sourceStart: 0,
                sourceEnd: 0,
                source: `- [${item.checked ? "x" : " "}] ${item.text}`,
              })) ?? [],
            task,
          },
        });
      }
      if (input.expected_version !== String(task.version))
        return fail("CONFLICT");
      switch (name) {
        case "tasks_plan":
          task.plan = input.plan as Plan | null;
          break;
        case "tasks_deadline":
          task.deadline = input.deadline as string | null;
          break;
        case "tasks_inbox":
          task.inbox = input.inbox as boolean;
          break;
        case "tasks_complete": {
          if (task.tracking && typeof input.trackedValue !== "number")
            return fail();
          task.status = "completed";
          task.version++;
          const operation = {
            request_id: input.invocation_id,
            path: input.path,
            disposition: "completed",
          };
          receipts.set(input.invocation_id, operation);
          return reply({ operation });
        }
        default:
          return fail();
      }
      task.version++;
      return reply({ kind: "snapshot" });
    },
  };
}
