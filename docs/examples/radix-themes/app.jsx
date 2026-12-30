import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import {
  Box, Button, Callout, Card, Container, Flex, Grid, Heading, Link, Popover,
  Separator, Text, Theme,
} from "@radix-ui/themes";
import { createReleaseColors, defaultBrand, materials, surfaces } from "./theme.js";

const query = new URLSearchParams(location.search);
const stock = query.has("stock");
const initial = { appearance: "light", tinted: false, brand: defaultBrand, material: "sheer" };
const background = ({ appearance, tinted }) => ({ ...surfaces[appearance], ...(tinted && surfaces.tinted) });

function reportError(error) {
  console.error(error);
  return error.message;
}

async function renderReleaseDesk() {
  const root = createRoot(document.getElementById("root"));
  try {
    const model = stock ? null : await createReleaseColors();
    // The model lives for this page. Dispose it together with the React root when embedding.
    root.render(<ReleaseDesk model={model} />);
  } catch (error) {
    root.render(<p role="alert">Could not start Lab Colors: {reportError(error)}</p>);
  }
}

function ReleaseDesk({ model }) {
  const owner = useRef(null);
  const scope = useRef(null);
  const desired = useRef(initial);
  const [settings, setSettings] = useState(initial);
  const [status, setStatus] = useState("Loading");
  const [paint, setPaint] = useState("stock");
  const [approved, setApproved] = useState(false);

  function trackPaint(view) {
    setPaint("first-frame");
    const settled = view.settled;
    const latest = () => scope.current === view && view.settled === settled;
    settled.then(({ frame }) => {
      if (latest()) setPaint(frame.optimality);
    }, error => {
      if (latest()) {
        setPaint("refinement-error");
        setStatus(`Colors could not be refined: ${reportError(error)}`);
      }
    });
  }

  useEffect(() => {
    const connecting = new AbortController();
    async function connect() {
      if (model) {
        const view = await model.attach(owner.current, { surfaces: background(initial) }, { signal: connecting.signal });
        if (connecting.signal.aborted) { view.dispose(); return; }
        scope.current = view;
        trackPaint(view);
      }
      setStatus("Ready");
    }
    connect().catch(error => {
      if (!connecting.signal.aborted) setStatus(`Could not start Lab Colors: ${reportError(error)}`);
    });
    return () => {
      connecting.abort();
      const view = scope.current;
      scope.current = null;
      view?.dispose();
    };
  }, [model]);

  async function change(patch) {
    const view = scope.current;
    if (model && !view) return;
    const next = { ...desired.current, ...patch };
    desired.current = next;
    try {
      const result = await view?.update({
        surfaces: background(next),
        palette: { brand: next.brand },
        materials: { tint: materials[next.material] },
      });
      if (desired.current !== next || scope.current !== view) return;
      if (result && !result.ok) {
        desired.current = settings;
        setStatus(`Not changed: ${result.frame.state}`);
        return;
      }
      if (view) trackPaint(view);
      setStatus("Ready");
      setSettings(next);
    } catch (error) {
      if (desired.current !== next || scope.current !== view || error.name === "AbortError") return;
      desired.current = settings;
      setStatus(`Not changed: ${reportError(error)}`);
    }
  }

  return (
    <Theme
      ref={owner}
      id="release-theme"
      appearance={settings.appearance}
      accentColor="indigo"
      grayColor="slate"
      panelBackground="solid"
      radius="large"
      className={paint === "stock" ? "release-page" : "release-page release-colors"}
      data-appearance={settings.appearance}
      data-brand={settings.brand}
      data-tinted={settings.tinted}
      data-material={settings.material}
      data-approved={approved}
      data-paint={paint}
      data-status={status}
      data-stock-press={query.has("stock-press") || undefined}
    >
      <Container size="3" px="6" py="8">
        <Flex mb="8" gap="4" direction={{ initial: "column", md: "row" }} justify="between" align={{ initial: "start", md: "center" }}>
          <Text size="2" weight="bold">Lab Colors · Radix Themes</Text>
          <Flex gap="2" wrap="wrap" aria-label="Preview settings">
            <Button id="toggle-appearance" color="gray" variant="outline" disabled={status === "Loading"} onClick={() => change({ appearance: desired.current.appearance === "light" ? "dark" : "light" })}>
              {settings.appearance === "light" ? "Dark appearance" : "Light appearance"}
            </Button>
            <Button id="toggle-surface" color="gray" variant="outline" aria-pressed={settings.tinted} disabled={status === "Loading"} onClick={() => change({ tinted: !desired.current.tinted })}>Tint panel</Button>
            <Flex asChild align="center" gap="2" px="2">
              <label><Text size="2">Brand</Text><input id="brand" type="color" value={settings.brand}
                disabled={status === "Loading" || stock} onChange={event => change({ brand: event.target.value })} /></label>
            </Flex>
            <Button id="toggle-material" color="gray" variant="outline" disabled={status === "Loading" || stock} onClick={() => change({ material: desired.current.material === "sheer" ? "dense" : "sheer" })}>
              Status opacity: {Math.round(materials[settings.material] * 100)}%
            </Button>
            <Button id="reset-settings" color="gray" variant="ghost" disabled={status === "Loading" || Object.keys(initial).every(key => settings[key] === initial[key])} onClick={() => change(initial)}>Reset</Button>
          </Flex>
        </Flex>

        <Flex asChild direction="column" gap="6">
          <main>
            <Box>
              <Heading as="h1" size="8" mb="3">Release approvals</Heading>
              <Text as="p" color="gray" size="3">Review the final checks before handing the release to operations.</Text>
              <Box mt="3"><Link id="canvas-link" color="indigo" href="#release-notes" underline="always" size="2">Jump to release notes</Link></Box>
              <Text as="p" role="status" size="2" mt="2" hidden={status === "Ready"}>{status}</Text>
            </Box>

            <Grid columns={{ initial: "1", md: "2" }} gap="5" align="start">
              <Card id="approval-panel" variant="surface" size="3">
                <Flex direction="column" gap="4">
                  <Flex as="div" justify="between" align="baseline" gap="3">
                    <Heading as="h2" size="5">June storefront</Heading>
                    <Text size="2" color="gray">RC-03</Text>
                  </Flex>
                  <Text as="p" size="2" color="gray">Ready for a manual rollout to the first ten stores.</Text>
                  <Separator id="release-separator" size="4" color="indigo" />
                  <Callout.Root id="warning-callout" color="orange" variant="soft">
                    <Callout.Icon aria-hidden="true">!</Callout.Icon>
                    <Callout.Text><strong>Manual check.</strong> Confirm the tablet receipt layout.</Callout.Text>
                  </Callout.Root>
                  <Callout.Root id="passed-callout" color="green" variant="soft">
                    <Callout.Icon aria-hidden="true">✓</Callout.Icon>
                    <Callout.Text><strong>42 checks passed.</strong> Payments and stock sync are clear.</Callout.Text>
                  </Callout.Root>
                  <Flex justify="between" align="center" gap="4" mt="1">
                    <Link id="release-link" color="indigo" href="#release-notes" underline="always" size="2">Review notes</Link>
                    <Popover.Root>
                      <Popover.Trigger>
                        <Button id="release-button" className="release-action" variant="solid">{approved ? "Approved" : "Review release"}</Button>
                      </Popover.Trigger>
                      <Popover.Content
                        id="approval-popover"
                        className="release-popup"
                        container={query.has("unscoped-portal") ? undefined : owner.current}
                        width="320px"
                        align="end"
                      >
                        <Flex direction="column" gap="3">
                          <Heading as="h2" size="4">Handoff to operations</Heading>
                          <Text as="p" size="2">This records your approval of the tablet receipt check.</Text>
                          <Popover.Close>
                            <Button id="confirm-button" className="release-action" variant="solid" onClick={() => setApproved(true)}>Confirm approval</Button>
                          </Popover.Close>
                        </Flex>
                      </Popover.Content>
                    </Popover.Root>
                  </Flex>
                </Flex>
              </Card>

              <Card id="release-notes" size="3" variant="surface">
                <Flex direction="column" gap="4">
                  <Heading as="h2" size="5">Release notes</Heading>
                  <Text as="p" size="3">The release updates the receipt template and adds a faster stock reconciliation path.</Text>
                  <Separator size="4" color="gray" />
                  <Text as="p" size="2" color="gray">Owner: Retail operations<br />Rollout: Monday, 09:00 UTC</Text>
                  <Box><Button id="neutral-control" color="gray" variant="soft" disabled>Rollout not started</Button></Box>
                </Flex>
              </Card>
            </Grid>
          </main>
        </Flex>
      </Container>
    </Theme>
  );
}

await renderReleaseDesk();
