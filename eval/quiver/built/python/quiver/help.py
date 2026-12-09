"""HELP: what every statement, command, procedure and function does.

tests/test_help.py checks that everything the product offers is covered.
"""

from .errors import QueryError

GROUPS = ("reading", "writing", "schema", "transactions", "procedures", "administration", "session")


class Entry:
    def __init__(self, group, name, purpose, form, description, example):
        self.group = group
        self.name = name
        self.purpose = purpose
        self.form = form
        self.description = description
        self.example = example


def _e(group, name, purpose, form, description, example):
    return Entry(group, name, purpose, form, description, example)


ENTRIES = [
    # ------------------------------------------------------------ reading
    _e("reading", "MATCH", "find the parts of the graph that fit a pattern",
       "MATCH pattern [, pattern ...] [WHERE condition]",
       "Binds variables to every way the pattern fits. A relationship is used at most once per match; "
       "rows come in order of the nodes' and relationships' creation.",
       'MATCH (a:Person)-[:KNOWS]->(b) WHERE a.name = "Ann" RETURN b.name'),
    _e("reading", "OPTIONAL MATCH", "match a pattern, keeping rows where it is not found",
       "OPTIONAL MATCH pattern [WHERE condition]",
       "Like MATCH, but a row with no match is kept with the new variables null.",
       "MATCH (p:Person) OPTIONAL MATCH (p)-[:OWNS]->(c) RETURN p.name, c"),
    _e("reading", "WHERE", "keep only the rows for which a condition is true",
       "WHERE condition",
       "Follows MATCH, OPTIONAL MATCH, WITH or CALL ... YIELD. A condition that is null counts as false.",
       "MATCH (p:Person) WHERE p.age > 30 AND p.name STARTS WITH \"A\" RETURN p"),
    _e("reading", "RETURN", "choose the columns a statement returns",
       "RETURN [DISTINCT] expression [AS name], ... [ORDER BY ...] [SKIP n] [LIMIT n]",
       "Ends a query. Aggregates group the rows by the other columns. RETURN * returns every variable.",
       "MATCH (p:Person) RETURN p.city, count(*) AS people"),
    _e("reading", "WITH", "pass rows on to the next part of a query",
       "WITH [DISTINCT] expression [AS name], ... [ORDER BY ...] [SKIP n] [LIMIT n] [WHERE condition]",
       "Like RETURN, but the query goes on; only what WITH names is visible afterwards.",
       "MATCH (p:Person) WITH p.city AS city, count(*) AS n WHERE n > 1 RETURN city"),
    _e("reading", "UNWIND", "turn a list into rows",
       "UNWIND list AS name",
       "Gives one row per item; an empty list or null gives none.",
       "UNWIND [1, 2, 3] AS x RETURN x * 10"),
    _e("reading", "ORDER BY", "sort the rows of RETURN or WITH",
       "ORDER BY expression [ASC|DESC], ...",
       "Sorts by each expression in turn; null comes last going up. Sorting is stable.",
       "MATCH (p:Person) RETURN p.name ORDER BY p.age DESC, p.name"),
    _e("reading", "SKIP", "leave out the first rows",
       "SKIP n",
       "Applies after ORDER BY; n is a whole number that is not negative.",
       "MATCH (p:Person) RETURN p.name ORDER BY p.name SKIP 10"),
    _e("reading", "LIMIT", "keep at most a number of rows",
       "LIMIT n",
       "Applies after ORDER BY and SKIP; n is a whole number that is not negative.",
       "MATCH (p:Person) RETURN p.name ORDER BY p.name LIMIT 5"),
    _e("reading", "UNION", "join the rows of several queries",
       "query UNION [ALL] query ...",
       "Every part returns the same columns. UNION removes duplicate rows, UNION ALL keeps them.",
       "MATCH (p:Person) RETURN p.name AS n UNION MATCH (c:City) RETURN c.name AS n"),
    _e("reading", "CALL { }", "run a subquery for each row",
       "CALL { [WITH variables] query }",
       "Joins the subquery's rows to each incoming row; WITH at its start brings variables in.",
       "MATCH (p:Person) CALL { WITH p MATCH (p)-[:KNOWS]->(f) RETURN count(f) AS n } RETURN p.name, n"),
    _e("reading", "FROM", "read another graph",
       "FROM graph MATCH pattern ...",
       "The MATCH reads the named graph; writing still goes to the graph in use.",
       "FROM archive MATCH (p:Person) RETURN p.name"),
    _e("reading", "shortestPath", "match one shortest path between two nodes",
       "MATCH p = shortestPath((a)-[:TYPE*]-(b)) | allShortestPaths(...)",
       "Of several equally short paths, the first in the usual order; allShortestPaths gives them all.",
       'MATCH (a {name: "A"}), (b {name: "F"}) MATCH p = shortestPath((a)-[*]-(b)) RETURN p'),
    _e("reading", "CASE", "choose a value by conditions",
       "CASE [value] WHEN a THEN b ... [ELSE c] END",
       "Takes the first branch whose WHEN matches; without ELSE the result is null.",
       'RETURN CASE WHEN 1 > 2 THEN "yes" ELSE "no" END AS answer'),
    _e("reading", "PROFILE", "run a query and show the rows each clause passed on",
       "PROFILE query",
       "After the usual output prints CLAUSE, ROWS and DETAIL for every clause.",
       "PROFILE MATCH (p:Person) WHERE p.age > 30 RETURN p.name"),
    _e("reading", "| csv", "print a result as comma-separated values",
       "statement | csv",
       "A header line and a line per row; text loses its quotes.",
       "MATCH (p:Person) RETURN p.name, p.age | csv"),
    _e("reading", "| json", "print a result as JSON",
       "statement | json",
       "An array of objects, one per row, with two spaces of indentation.",
       "MATCH (p:Person) RETURN p.name AS name | json"),
    _e("reading", "| count", "print only how many rows a result has",
       "statement | count",
       "Prints the number of rows instead of the table.",
       "MATCH (p:Person) RETURN p | count"),
    _e("reading", "SHOW LABELS", "list the labels in use and how many nodes have each",
       "SHOW LABELS", "A table of LABEL and NODES, in label order.", "SHOW LABELS"),
    _e("reading", "SHOW TYPES", "list the relationship types in use",
       "SHOW TYPES", "A table of TYPE and RELATIONSHIPS, in type order.", "SHOW TYPES"),
    _e("reading", "SHOW KEYS", "list the property names in use",
       "SHOW KEYS", "A table of KEY, NODES and RELATIONSHIPS.", "SHOW KEYS"),
    _e("reading", "SHOW SCHEMA", "list which labels are joined by which relationship types",
       "SHOW SCHEMA", "A table of FROM, TYPE, TO and COUNT; a node without labels counts as -.",
       "SHOW SCHEMA"),
    _e("reading", "SHOW STATS", "count the nodes, relationships, labels, types, indexes and constraints",
       "SHOW STATS", "One row with each count.", "SHOW STATS"),
    # ------------------------------------------------------------ writing
    _e("writing", "CREATE", "create nodes and relationships",
       "CREATE pattern [, pattern ...]",
       "Creates every node and relationship of the pattern that is not already a variable. "
       "A relationship needs one type and a direction.",
       'CREATE (:Person {name: "Ann"})-[:KNOWS {since: 2020}]->(:Person {name: "Bob"})'),
    _e("writing", "MERGE", "find a pattern, or create it if it is not there",
       "MERGE pattern [ON CREATE SET ...] [ON MATCH SET ...]",
       "Matches the whole pattern; if nothing matches, creates it whole (apart from variables already bound).",
       'MERGE (c:City {name: "Leeds"}) ON CREATE SET c.new = true'),
    _e("writing", "SET", "set properties and labels",
       "SET n.key = value, n += map, n = map, n:Label, ...",
       "Setting a property to null removes it. Every assignment sees the values from before the statement.",
       'MATCH (p:Person {name: "Ann"}) SET p.age = 31, p:Admin'),
    _e("writing", "REMOVE", "remove properties and labels",
       "REMOVE n.key, n:Label, ...",
       "Removes each named property or label where it is present.",
       "MATCH (p:Person) REMOVE p.nickname"),
    _e("writing", "DELETE", "delete nodes and relationships",
       "DELETE expression, ...",
       "A node that still has relationships cannot be deleted; use DETACH DELETE.",
       "MATCH (a)-[r:KNOWS]->(b) DELETE r"),
    _e("writing", "DETACH DELETE", "delete nodes together with their relationships",
       "DETACH DELETE expression, ...",
       "Deletes each node and every relationship touching it.",
       'MATCH (p:Person {name: "Ann"}) DETACH DELETE p'),
    _e("writing", "FOREACH", "run updating clauses for each item of a list",
       "FOREACH (name IN list | clauses)",
       "Passes the incoming rows on unchanged.",
       'MATCH (p:Person) FOREACH (t IN ["a", "b"] | CREATE (p)-[:HAS]->(:Tag {name: t}))'),
    _e("writing", "LOAD CSV", "read the comma-separated lines that follow the statement",
       "LOAD CSV [WITH HEADERS] AS row ... (data lines, then a line with a full stop)",
       "Runs the rest of the statement once per line; with headers row is a map, otherwise a list.",
       "LOAD CSV WITH HEADERS AS row CREATE (:Person {name: row.name})"),
    # ------------------------------------------------------------ schema
    _e("schema", "CREATE INDEX", "index a property of nodes with a label",
       "CREATE INDEX ON :Label(key)",
       "Speeds up finding nodes by that property; never changes results.",
       "CREATE INDEX ON :Person(name)"),
    _e("schema", "DROP INDEX", "remove an index",
       "DROP INDEX ON :Label(key)", "Removes an index made with CREATE INDEX.",
       "DROP INDEX ON :Person(name)"),
    _e("schema", "CREATE TEXT INDEX", "index the words of a text property",
       "CREATE TEXT INDEX ON :Label(key)",
       "Words are runs of letters and digits, lower-cased; text.search uses them.",
       "CREATE TEXT INDEX ON :Doc(body)"),
    _e("schema", "DROP TEXT INDEX", "remove a text index",
       "DROP TEXT INDEX ON :Label(key)", "Removes an index made with CREATE TEXT INDEX.",
       "DROP TEXT INDEX ON :Doc(body)"),
    _e("schema", "SHOW INDEXES", "list the indexes",
       "SHOW INDEXES", "A table of LABEL, PROPERTY, ENTRIES and KIND (value or text).", "SHOW INDEXES"),
    _e("schema", "CREATE CONSTRAINT", "add a rule that nodes with a label must keep",
       "CREATE CONSTRAINT ON (n:Label) ASSERT n.key IS UNIQUE | exists(n.key) | n.key IS type | condition",
       "Types are INTEGER, FLOAT, NUMBER, STRING, BOOLEAN, DATE and LIST. "
       "A statement that would break a constraint fails.",
       "CREATE CONSTRAINT ON (p:Person) ASSERT p.email IS UNIQUE"),
    _e("schema", "DROP CONSTRAINT", "remove a constraint",
       "DROP CONSTRAINT ON (n:Label) ASSERT ...", "Uses the same wording as when it was created.",
       "DROP CONSTRAINT ON (p:Person) ASSERT p.email IS UNIQUE"),
    _e("schema", "SHOW CONSTRAINTS", "list the constraints",
       "SHOW CONSTRAINTS", "A table of LABEL, PROPERTY, KIND and DETAIL.", "SHOW CONSTRAINTS"),
    _e("schema", "RENAME LABEL", "rename a label everywhere",
       "RENAME LABEL Old TO New",
       "Renames it on nodes and in indexes, constraints, stored queries and triggers.",
       "RENAME LABEL Person TO Human"),
    _e("schema", "RENAME TYPE", "rename a relationship type everywhere",
       "RENAME TYPE OLD TO NEW",
       "Renames it on relationships and in stored queries and triggers.",
       "RENAME TYPE KNOWS TO FRIEND_OF"),
    _e("schema", "RENAME KEY", "rename a property of nodes with a label, or of relationships of a type",
       "RENAME KEY :Label(old) TO new | RENAME KEY [:TYPE](old) TO new",
       "Refused if some of those nodes or relationships already have the new name.",
       "RENAME KEY :Person(name) TO title"),
    # ------------------------------------------------------------ transactions
    _e("transactions", "BEGIN", "start a transaction",
       "BEGIN", "Statements until COMMIT or ROLLBACK are kept or undone together.", "BEGIN"),
    _e("transactions", "COMMIT", "keep what the transaction did",
       "COMMIT", "Ends the open transaction.", "COMMIT"),
    _e("transactions", "ROLLBACK", "undo everything the transaction did",
       "ROLLBACK", "Ends the open transaction, undoing it, including the numbers it gave out.",
       "ROLLBACK"),
    _e("transactions", "HISTORY", "list the statements that changed the database",
       "HISTORY [n]", "A table of NO, STATEMENT and EFFECT; with n, only the last n.", "HISTORY 5"),
    _e("transactions", "UNDO", "reverse the most recent change",
       "UNDO", "Reverses the last statement or transaction in the history completely.", "UNDO"),
    _e("transactions", "REDO", "put back what UNDO reversed",
       "REDO", "Runs the undone statement again; any new change empties what can be redone.", "REDO"),
    _e("transactions", "CHECKPOINT", "remember the whole database under a name",
       "CHECKPOINT name", "Using a name again replaces it. Not allowed inside a transaction.",
       "CHECKPOINT before_import"),
    _e("transactions", "RESTORE", "put the database back to a checkpoint",
       "RESTORE name", "Numbers already given out are not used again. Not allowed inside a transaction.",
       "RESTORE before_import"),
    _e("transactions", "DIFF", "compare the database with a checkpoint",
       "DIFF name", "A table of CHANGE, KIND, ID and DETAIL, or no differences.", "DIFF before_import"),
    _e("transactions", "SHOW CHECKPOINTS", "list the checkpoints",
       "SHOW CHECKPOINTS", "A table of NAME, NODES and RELATIONSHIPS in the order they were made.",
       "SHOW CHECKPOINTS"),
    _e("transactions", "DROP CHECKPOINT", "forget a checkpoint",
       "DROP CHECKPOINT name", "Removes a checkpoint.", "DROP CHECKPOINT before_import"),
    # ------------------------------------------------------------ procedures
    _e("procedures", "CALL", "call a procedure or stored query",
       "CALL name(arguments) [YIELD column [AS name], ... [WHERE condition]]",
       "Without YIELD and on its own, prints every column the procedure returns.",
       "CALL algo.degree() YIELD node, total RETURN node, total"),
    _e("procedures", "algo.degree", "count each node's relationships",
       "CALL algo.degree([type]) YIELD node, in, out, total",
       "Counts incoming and outgoing relationships, optionally of one type.",
       "CALL algo.degree(\"KNOWS\") YIELD node, out RETURN node, out"),
    _e("procedures", "algo.components", "find the connected parts of the graph",
       "CALL algo.components([type]) YIELD node, component",
       "Nodes joined by relationships either way share a component, numbered from 1 by earliest node.",
       "CALL algo.components() YIELD node, component RETURN component, count(*)"),
    _e("procedures", "algo.dijkstra", "find the cheapest path between two nodes",
       "CALL algo.dijkstra(from, to, \"property\" [, \"both\"]) YIELD path, cost",
       "Each relationship costs its value for the property; ties go to fewer relationships, "
       "then the path found first.",
       'MATCH (a {name: "A"}), (b {name: "D"}) CALL algo.dijkstra(a, b, "km") YIELD path, cost '
       'RETURN path, cost'),
    _e("procedures", "algo.distances", "find the cost of the cheapest path to every reachable node",
       "CALL algo.distances(from, \"property\" [, \"both\"]) YIELD node, cost",
       "Cheapest first, then in node order.",
       'MATCH (a {name: "A"}) CALL algo.distances(a, "km") YIELD node, cost RETURN node, cost'),
    _e("procedures", "algo.pagerank", "rank nodes by the relationships pointing at them",
       "CALL algo.pagerank(iterations, damping) YIELD node, score",
       "Classic PageRank; a node with no outgoing relationships shares its score with all.",
       "CALL algo.pagerank(20, 0.85) YIELD node, score RETURN node, score"),
    _e("procedures", "algo.triangles", "count the triangles each node is part of",
       "CALL algo.triangles() YIELD node, triangles",
       "Relationships count as undirected; duplicates and loops are ignored.",
       "CALL algo.triangles() YIELD node, triangles RETURN sum(triangles) / 3"),
    _e("procedures", "algo.toposort", "order nodes so relationships of a type go forwards",
       "CALL algo.toposort(type) YIELD node, position",
       "Among nodes that could come next, the earliest created comes first; a cycle is an error.",
       'CALL algo.toposort("BEFORE") YIELD node, position RETURN position, node'),
    _e("procedures", "algo.cycles", "find the cycles (closed paths) of a relationship type",
       "CALL algo.cycles(type) YIELD cycle",
       "Each cycle once, from its earliest node; shortest first.",
       'CALL algo.cycles("BEFORE") YIELD cycle RETURN cycle'),
    _e("procedures", "algo.layers", "put nodes in layers along relationships of a type",
       "CALL algo.layers(type) YIELD node, layer",
       "Layer 1 has nothing pointing at it; otherwise one more than the highest layer pointing at it.",
       'CALL algo.layers("BEFORE") YIELD node, layer RETURN layer, collect(node)'),
    _e("procedures", "algo.bfs", "find the nodes within a number of steps of a node",
       "CALL algo.bfs(start, depth [, type [, \"out\"|\"in\"]]) YIELD node, distance",
       "Follows relationships either way unless a direction is given; nearest first.",
       'MATCH (a {name: "Ann"}) CALL algo.bfs(a, 2) YIELD node, distance RETURN node, distance'),
    _e("procedures", "algo.common", "find the nodes next to both of two nodes",
       "CALL algo.common(a, b) YIELD node", "In node order.",
       "MATCH (a {name: \"Ann\"}), (b {name: \"Di\"}) CALL algo.common(a, b) YIELD node RETURN node"),
    _e("procedures", "algo.jaccard", "score how alike two nodes' neighbours are",
       "CALL algo.jaccard(a, b) YIELD score",
       "Nodes next to both divided by nodes next to either; 0.0 when neither has any.",
       "MATCH (a {name: \"Ann\"}), (b {name: \"Di\"}) CALL algo.jaccard(a, b) YIELD score RETURN score"),
    _e("procedures", "algo.similar", "find the nodes most like a node",
       "CALL algo.similar(a, n) YIELD node, score",
       "The n best by Jaccard score, leaving out a and scores of 0; highest first.",
       "MATCH (a {name: \"Ann\"}) CALL algo.similar(a, 3) YIELD node, score RETURN node, score"),
    _e("procedures", "text.search", "find nodes by the words of their text-indexed properties",
       "CALL text.search(\"words\" [, label]) YIELD node, score",
       "Every word must appear; word* matches a prefix; a OR b needs one. Highest score first.",
       'CALL text.search("graph database*") YIELD node, score RETURN node, score'),
    _e("procedures", "DEFINE", "store a query under a name",
       "DEFINE name(parameter, ...) AS query",
       "The query uses its parameters as $parameter; it may be run with RUN or CALL.",
       "DEFINE older(min) AS MATCH (p:Person) WHERE p.age > $min RETURN p.name AS name"),
    _e("procedures", "RUN", "run a stored query",
       "RUN name(arguments)", "Prints what the stored query returns.", "RUN older(30)"),
    _e("procedures", "DROP QUERY", "forget a stored query",
       "DROP QUERY name", "Removes a stored query.", "DROP QUERY older"),
    _e("procedures", "SHOW QUERIES", "list the stored queries",
       "SHOW QUERIES", "A table of NAME, PARAMETERS and QUERY.", "SHOW QUERIES"),
    _e("procedures", "CREATE TRIGGER", "run clauses whenever nodes with a label change",
       "CREATE TRIGGER name ON CREATE|DELETE (n:Label) DO clauses | ON SET (n:Label).key DO clauses",
       "Runs after the statement, once per node; ON SET also sees $old and $new.",
       "CREATE TRIGGER stamp ON CREATE (p:Person) DO SET p.created = date()"),
    _e("procedures", "DROP TRIGGER", "remove a trigger",
       "DROP TRIGGER name", "Removes a trigger.", "DROP TRIGGER stamp"),
    _e("procedures", "SHOW TRIGGERS", "list the triggers",
       "SHOW TRIGGERS", "A table of NAME, EVENT, LABEL, PROPERTY and ACTION.", "SHOW TRIGGERS"),
    # ------------------------------------------------------------ administration
    _e("administration", "CREATE GRAPH", "add a graph to the database",
       "CREATE GRAPH name", "Each graph has its own nodes, numbering, indexes, constraints and triggers.",
       "CREATE GRAPH archive"),
    _e("administration", "DROP GRAPH", "remove a graph",
       "DROP GRAPH name", "Neither main nor the graph in use can be dropped.", "DROP GRAPH archive"),
    _e("administration", "USE", "switch to another graph",
       "USE name", "Statements then read and write that graph.", "USE archive"),
    _e("administration", "COPY GRAPH", "copy a graph",
       "COPY GRAPH from TO to", "Replaces the target if it exists, keeping the numbering.",
       "COPY GRAPH main TO backup"),
    _e("administration", "SHOW GRAPHS", "list the graphs",
       "SHOW GRAPHS", "A table of NAME, NODES, RELATIONSHIPS and IN USE.", "SHOW GRAPHS"),
    _e("administration", "CREATE USER", "add a user with a role",
       "CREATE USER name ROLE role", "Roles are admin, writer, reader or one made with CREATE ROLE.",
       "CREATE USER vic ROLE reader"),
    _e("administration", "CREATE ROLE", "add a role with no access",
       "CREATE ROLE name", "Give it access with GRANT.", "CREATE ROLE hr"),
    _e("administration", "GRANT", "let a role read or write nodes with a label",
       "GRANT READ|WRITE ON :Label|* TO role", "ON * means every label.", "GRANT READ ON :Person TO hr"),
    _e("administration", "REVOKE", "take away a role's access",
       "REVOKE READ|WRITE ON :Label|* FROM role", "Revoking a label from ON * leaves the rest.",
       "REVOKE READ ON :Salary FROM reader"),
    _e("administration", "SHOW USERS", "list the users",
       "SHOW USERS", "A table of USER and ROLE.", "SHOW USERS"),
    _e("administration", "SHOW ROLES", "list the roles",
       "SHOW ROLES", "A table of ROLE and how many USERS have it.", "SHOW ROLES"),
    _e("administration", "SHOW GRANTS", "list what each role may read and write",
       "SHOW GRANTS", "A table of ROLE, ACCESS and ON.", "SHOW GRANTS"),
    _e("administration", "DUMP", "print statements that rebuild the graph",
       "DUMP", "Indexes, constraints, stored queries, nodes, relationships, then triggers.", "DUMP"),
    _e("administration", "CHECK", "verify the database against itself",
       "CHECK", "Prints ok or one line per problem, in every graph and checkpoint.", "CHECK"),
    _e("administration", "REPAIR", "rebuild indexes and remove broken relationships",
       "REPAIR", "Constraint violations are reported, not fixed.", "REPAIR"),
    # ------------------------------------------------------------ session
    _e("session", ":param", "set or remove a parameter",
       ":param name => expression",
       "The value is used as $name in queries; null removes the parameter.",
       ':param name => "Ann"'),
    _e("session", ":params", "list the parameters, or remove them all",
       ":params [clear]", "A table of NAME and VALUE in name order.", ":params"),
    _e("session", ":today", "set the date that date() gives",
       ":today YYYY-MM-DD", "Without it, today is 2025-01-01.", ":today 2025-06-30"),
    _e("session", ":seed", "restart the sequence rand(n) draws from",
       ":seed k", "The same seed always gives the same numbers; a script starts as if with :seed 42.",
       ":seed 7"),
    _e("session", ":login", "switch user",
       ":login name", "A script starts as root, an admin.", ":login vic"),
    _e("session", ":limit", "limit what one statement may do",
       ":limit rows|steps|changes N | :limit NAME off | :limit admins on|off",
       "A statement that goes over a limit fails and changes nothing. Only an admin may set limits.",
       ":limit rows 1000"),
    _e("session", ":limits", "list the limits",
       ":limits", "A table of LIMIT and VALUE (off if none).", ":limits"),
    _e("session", ":debug", "damage the database on purpose, for support",
       ":debug corrupt index|edge|constraint", "Admin only; REPAIR and CHECK deal with the damage.",
       ":debug corrupt index"),
    _e("session", "HELP", "explain statements, commands and functions",
       "HELP [name | FUNCTIONS | SEARCH text]",
       "Without a name lists everything; HELP FUNCTIONS lists the functions.",
       "HELP MATCH"),
]


# name, arguments, returns, description
FUNCTIONS = [
    ("abs", "number", "number", "the value without its sign"),
    ("all", "x IN list WHERE condition", "boolean", "whether the condition holds for every item"),
    ("allShortestPaths", "pattern", "paths", "every shortest path, in MATCH"),
    ("any", "x IN list WHERE condition", "boolean", "whether the condition holds for some item"),
    ("avg", "number", "float", "the average of a group"),
    ("ceil", "number", "float", "the number rounded up"),
    ("coalesce", "value, ...", "value", "the first argument that is not null"),
    ("collect", "value [ORDER BY ...]", "list", "the values of a group as a list"),
    ("count", "value | *", "integer", "how many values (or rows) a group has"),
    ("date", "[text | map]", "date", "a date, or today without an argument"),
    ("duration", "map", "map", "a duration of years, months, weeks and days"),
    ("duration.between", "date, date", "map", "the years, months and days from one date to another"),
    ("duration.inDays", "date, date", "integer", "the days from one date to another"),
    ("endNode", "relationship", "node", "the node a relationship points to"),
    ("exists", "pattern | property", "boolean", "whether a pattern can be matched, or a property is set"),
    ("floor", "number", "float", "the number rounded down"),
    ("head", "list", "value", "the first item"),
    ("id", "node | relationship", "string", "the id, as n1 or e1"),
    ("keys", "map | node | relationship", "list", "the property names"),
    ("labels", "node", "list", "the node's labels"),
    ("last", "list", "value", "the last item"),
    ("left", "text, n", "string", "the first n characters"),
    ("length", "path", "integer", "the number of relationships in a path"),
    ("lTrim", "text", "string", "the text without leading spaces"),
    ("max", "value", "value", "the largest value of a group"),
    ("median", "number", "float", "the middle value of a group"),
    ("min", "value", "value", "the smallest value of a group"),
    ("mode", "value", "value", "the most common value of a group"),
    ("nodes", "path", "list", "the nodes of a path"),
    ("none", "x IN list WHERE condition", "boolean", "whether the condition holds for no item"),
    ("percentileCont", "number, p", "float", "the interpolated percentile of a group"),
    ("percentileDisc", "number, p", "number", "the value at or below the percentile of a group"),
    ("properties", "node | relationship | map", "map", "all the properties"),
    ("rand", "n", "integer", "a whole number from 0 to n - 1, from a fixed sequence (see :seed)"),
    ("range", "start, end [, step]", "list", "the whole numbers from start to end"),
    ("reduce", "acc = start, x IN list | expression", "value", "a value built up over a list"),
    ("relationships", "path", "list", "the relationships of a path"),
    ("replace", "text, from, to", "string", "the text with every from replaced"),
    ("reverse", "list | text", "list | string", "the items or characters in reverse order"),
    ("right", "text, n", "string", "the last n characters"),
    ("round", "number", "float", "the nearest whole number, halves rounded up"),
    ("rTrim", "text", "string", "the text without trailing spaces"),
    ("shortestPath", "pattern", "path", "one shortest path, in MATCH"),
    ("sign", "number", "integer", "-1, 0 or 1"),
    ("single", "x IN list WHERE condition", "boolean", "whether the condition holds for exactly one item"),
    ("size", "list | text", "integer", "the number of items or characters"),
    ("split", "text, separator", "list", "the pieces of the text"),
    ("startNode", "relationship", "node", "the node a relationship starts from"),
    ("stdev", "number", "float", "the sample standard deviation of a group"),
    ("stdevp", "number", "float", "the population standard deviation of a group"),
    ("substring", "text, start [, length]", "string", "part of the text"),
    ("sum", "number", "number", "the total of a group"),
    ("tail", "list", "list", "every item but the first"),
    ("toFloat", "value", "float", "the value as a decimal number, or null"),
    ("toInteger", "value", "integer", "the value as a whole number, or null"),
    ("toLower", "text", "string", "the text in lower case"),
    ("toString", "value", "string", "the value as text"),
    ("toUpper", "text", "string", "the text in upper case"),
    ("trim", "text", "string", "the text without surrounding spaces"),
    ("type", "relationship", "string", "the relationship's type"),
    ("variance", "number", "float", "the sample variance of a group"),
]


def listing():
    rows = []
    for group in GROUPS:
        rows += [[e.name, e.purpose] for e in ENTRIES if e.group == group]
    return rows


def functions_table():
    return [[name, args, returns] for name, args, returns, _ in sorted(FUNCTIONS, key=lambda f: f[0].lower())]


def search(text):
    t = text.lower()
    rows = []
    for group in GROUPS:
        rows += [[e.name, e.purpose] for e in ENTRIES
                 if e.group == group and (t in e.name.lower() or t in e.purpose.lower())]
    return rows


def describe(name):
    """The lines HELP name prints."""
    wanted = " ".join(name.split()).lower()
    for e in ENTRIES:
        if e.name.lower() == wanted:
            return [e.form, e.description, "example: " + e.example]
    for fname, args, returns, description in FUNCTIONS:
        if fname.lower() == wanted:
            return ["%s(%s) -> %s" % (fname, args, returns), description[0].upper() + description[1:] + ".",
                    "example: " + _function_example(fname)]
    raise QueryError("no help for " + name)


_FUNCTION_EXAMPLES = {
    "all": "RETURN all(x IN [1, 2] WHERE x > 0)",
    "any": "RETURN any(x IN [1, 2] WHERE x > 1)",
    "none": "RETURN none(x IN [1, 2] WHERE x > 5)",
    "single": "RETURN single(x IN [1, 2] WHERE x = 2)",
    "reduce": "RETURN reduce(t = 0, x IN [1, 2, 3] | t + x)",
    "shortestPath": "MATCH p = shortestPath((a {name: \"A\"})-[*]-(b {name: \"B\"})) RETURN p",
    "allShortestPaths": "MATCH p = allShortestPaths((a {name: \"A\"})-[*]-(b {name: \"B\"})) RETURN p",
    "exists": "MATCH (p) WHERE exists((p)-[:KNOWS]->()) RETURN p",
    "count": "MATCH (p:Person) RETURN count(*)",
    "collect": "MATCH (p:Person) RETURN collect(p.name ORDER BY p.age)",
    "percentileCont": "MATCH (p:Person) RETURN percentileCont(p.age, 0.9)",
    "percentileDisc": "MATCH (p:Person) RETURN percentileDisc(p.age, 0.9)",
    "duration.between": 'RETURN duration.between(date("2024-01-01"), date("2025-03-01"))',
    "duration.inDays": 'RETURN duration.inDays(date("2025-01-01"), date("2025-12-31"))',
    "date": 'RETURN date("2025-01-31").weekday',
    "duration": 'RETURN date("2025-01-31") + duration({months: 1})',
    "range": "RETURN range(1, 10, 3)",
    "substring": 'RETURN substring("hello", 1, 3)',
    "replace": 'RETURN replace("a-b", "-", "+")',
    "split": 'RETURN split("a,b", ",")',
    "left": 'RETURN left("hello", 2)',
    "right": 'RETURN right("hello", 2)',
    "coalesce": "RETURN coalesce(null, 1)",
}


def _function_example(name):
    if name in _FUNCTION_EXAMPLES:
        return _FUNCTION_EXAMPLES[name]
    args = dict((f[0], f[1]) for f in FUNCTIONS)[name]
    if args in ("node", "node | relationship", "map | node | relationship", "node | relationship | map"):
        return "MATCH (n) RETURN %s(n)" % name
    if args in ("relationship",):
        return "MATCH ()-[r]->() RETURN %s(r)" % name
    if args == "path":
        return "MATCH p = ()-[*]->() RETURN %s(p)" % name
    if args in ("number", "value") and name in ("avg", "sum", "min", "max", "median", "mode", "stdev",
                                                  "stdevp", "variance"):
        return "MATCH (p:Person) RETURN %s(p.age)" % name
    if args == "number":
        return "RETURN %s(-2.5)" % name
    if args == "list" or args == "list | text":
        return "RETURN %s([1, 2, 3])" % name
    if args == "text":
        return 'RETURN %s(" Ann ")' % name
    return "RETURN %s(1)" % name
