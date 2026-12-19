import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { open } from "@tauri-apps/plugin-dialog";
import { AppShell } from "@astryxdesign/core/AppShell";
import { AlertDialog } from "@astryxdesign/core/AlertDialog";
import { Badge } from "@astryxdesign/core/Badge";
import { Button } from "@astryxdesign/core/Button";
import { Card } from "@astryxdesign/core/Card";
import { FormLayout } from "@astryxdesign/core/FormLayout";
import { Heading } from "@astryxdesign/core/Heading";
import { Layout, LayoutContent } from "@astryxdesign/core/Layout";
import { List, ListItem } from "@astryxdesign/core/List";
import { NumberInput } from "@astryxdesign/core/NumberInput";
import { Section } from "@astryxdesign/core/Section";
import { SegmentedControl, SegmentedControlItem } from "@astryxdesign/core/SegmentedControl";
import { HStack, VStack } from "@astryxdesign/core/Stack";
import { Switch } from "@astryxdesign/core/Switch";
import { Text } from "@astryxdesign/core/Text";
import { TextInput } from "@astryxdesign/core/TextInput";

type DesktopStatus = {
  server: "stopped" | "running" | "degraded";
  endpoint: string | null;
  lan_endpoint: string | null;
  lan_access: boolean;
  installed_models: number;
  models: DesktopModel[];
  hardware: DesktopHardware;
  settings: DesktopSettings;
  metrics: DesktopMetrics | null;
  compatibility: DesktopCompatibility[];
  engine_diagnostic: string | null;
};

type DesktopCompatibility = { engine: string; model_id: string; outcome: string };

type DesktopSettings = {
  model_directory: string | null;
  engine: string | null;
  engine_path: string | null;
};

type DesktopMetrics = {
  active_requests: number;
  active_clients: number;
  queued_requests: number;
  completed_requests: number;
  rejected_requests: number;
};

type DesktopHardware = {
  total_memory_bytes: number;
  available_memory_bytes: number;
  available_storage_bytes: number;
  gpus: DesktopGpu[];
};

type DesktopGpu = {
  name: string;
  total_vram_bytes: number;
  driver_version: string | null;
};

type DesktopModel = {
  id: string;
  display_name: string;
  bytes: number;
  externally_managed: boolean;
  fit: ModelFit;
};

type ModelFit = {
  minimum_ram_bytes: number;
  recommended_ram_bytes: number;
  minimum_vram_bytes: number;
  memory: string;
  gpu: string | null;
};

type OllamaModel = {
  name: string;
  bytes: number;
  can_register_directly: boolean;
};

type EngineInspection = {
  binary: string;
  version: string;
  launch_ready: boolean;
};

type EngineRelease = {
  tag: string;
  name: string;
  url: string;
  published_at: string | null;
  assets: EngineReleaseAsset[];
};

type EngineReleaseAsset = {
  name: string;
  url: string;
  bytes: number;
  sha256: string | null;
};

type ServiceStart = {
  endpoint: string;
  api_key: string;
};

type BenchmarkReport = {
  engine: string;
  model_id: string;
  runs: { run: number; elapsed_ms: number; time_to_first_byte_ms: number | null; response_bytes: number; completion_tokens: number | null; tokens_per_second: number | null }[];
  median_elapsed_ms: number;
  median_time_to_first_byte_ms: number | null;
  median_tokens_per_second: number | null;
  warmup_runs: number;
};

type DesktopRepository = {
  id: string;
  revision: string;
  artifacts: DesktopRemoteArtifact[];
};

type DesktopRemoteArtifact = {
  id: string;
  files: number;
  bytes: number;
};

function formatBytes(bytes: number) {
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

function App() {
  const [status, setStatus] = useState<DesktopStatus | null>(null);
  const [error, setError] = useState("");
  const [isLoading, setIsLoading] = useState(true);
  const [modelPath, setModelPath] = useState("");
  const [isImporting, setIsImporting] = useState(false);
  const [ollamaModels, setOllamaModels] = useState<OllamaModel[]>([]);
  const [isDiscoveringOllamaModels, setIsDiscoveringOllamaModels] = useState(false);
  const [importingOllamaModel, setImportingOllamaModel] = useState("");
  const [modelUrl, setModelUrl] = useState("");
  const [downloadPath, setDownloadPath] = useState("");
  const [isDownloading, setIsDownloading] = useState(false);
  const [activeTransferId, setActiveTransferId] = useState("");
  const [isTransferPaused, setIsTransferPaused] = useState(false);
  const [repositoryInput, setRepositoryInput] = useState("");
  const [repository, setRepository] = useState<DesktopRepository | null>(null);
  const [isDiscoveringRepository, setIsDiscoveringRepository] = useState(false);
  const [selectedArtifact, setSelectedArtifact] = useState<DesktopRemoteArtifact | null>(null);
  const [artifactDestination, setArtifactDestination] = useState("");
  const [modelDirectory, setModelDirectory] = useState("");
  const [isSavingModelDirectory, setIsSavingModelDirectory] = useState(false);
  const [isDownloadingArtifact, setIsDownloadingArtifact] = useState(false);
  const [enginePath, setEnginePath] = useState("");
  const [selectedEngine, setSelectedEngine] = useState("llama.cpp");
  const [engine, setEngine] = useState<EngineInspection | null>(null);
  const [isCheckingEngine, setIsCheckingEngine] = useState(false);
  const [isSavingEngine, setIsSavingEngine] = useState(false);
  const [engineDownloadUrl, setEngineDownloadUrl] = useState("");
  const [engineChecksum, setEngineChecksum] = useState("");
  const [engineArchiveMember, setEngineArchiveMember] = useState("");
  const [isInstallingEngine, setIsInstallingEngine] = useState(false);
  const [engineRelease, setEngineRelease] = useState<EngineRelease | null>(null);
  const [isDiscoveringEngineRelease, setIsDiscoveringEngineRelease] = useState(false);
  const [selectedModelId, setSelectedModelId] = useState("");
  const [serverRoute, setServerRoute] = useState("native");
  const [ollamaModelName, setOllamaModelName] = useState("");
  const [removingModelId, setRemovingModelId] = useState("");
  const [verifyingModelId, setVerifyingModelId] = useState("");
  const [modelPendingDeletion, setModelPendingDeletion] = useState<DesktopModel | null>(null);
  const [deletingModelId, setDeletingModelId] = useState("");
  const [serviceKey, setServiceKey] = useState("");
  const [isStartingService, setIsStartingService] = useState(false);
  const [isStoppingService, setIsStoppingService] = useState(false);
  const [copied, setCopied] = useState("");
  const [maxConcurrentRequests, setMaxConcurrentRequests] = useState(1);
  const [maxQueuedRequests, setMaxQueuedRequests] = useState(0);
  const [requestTimeoutSeconds, setRequestTimeoutSeconds] = useState(120);
  const [lanAccess, setLanAccess] = useState(false);
  const [activeWorkspace, setActiveWorkspace] = useState("dashboard");
  const [benchmarkRuns, setBenchmarkRuns] = useState(3);
  const [benchmark, setBenchmark] = useState<BenchmarkReport | null>(null);
  const [isBenchmarking, setIsBenchmarking] = useState(false);
  const serviceIsActive = status?.server === "running" || status?.server === "degraded";

  async function refreshStatus() {
    setIsLoading(true);
    setError("");
    try {
      const nextStatus = await invoke<DesktopStatus>("status");
      setStatus(nextStatus);
      setModelDirectory(nextStatus.settings.model_directory ?? "");
      setSelectedEngine((current) => current || nextStatus.settings.engine || "llama.cpp");
      setEnginePath((current) => current || nextStatus.settings.engine_path || "");
      setSelectedModelId((current) => current || nextStatus.models[0]?.id || "");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not read local ForgeServe state.");
    } finally {
      setIsLoading(false);
    }
  }

  useEffect(() => {
    void refreshStatus();
  }, []);

  async function chooseFolder(target: (path: string) => void) {
    try {
      const path = await open({ directory: true, multiple: false });
      if (typeof path === "string") target(path);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not open the folder picker.");
    }
  }

  async function chooseGgufFile() {
    try {
      const path = await open({ multiple: false, filters: [{ name: "GGUF models", extensions: ["gguf"] }] });
      if (typeof path === "string") setModelPath(path);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not open the model picker.");
    }
  }

  async function chooseEngineFile() {
    try {
      const path = await open({ multiple: false, filters: [{ name: "Engine executable", extensions: ["exe"] }] });
      if (typeof path === "string") {
        setEnginePath(path);
        setEngine(null);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not open the executable picker.");
    }
  }

  async function importModel() {
    if (!modelPath.trim()) {
      return;
    }
    setIsImporting(true);
    setError("");
    try {
      await invoke<DesktopModel>("import_model", { path: modelPath.trim() });
      setModelPath("");
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not import this model.");
    } finally {
      setIsImporting(false);
    }
  }

  async function discoverOllamaModels() {
    setIsDiscoveringOllamaModels(true);
    setError("");
    try {
      setOllamaModels(await invoke<OllamaModel[]>("discover_local_ollama_models"));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not read the local Ollama model list.");
    } finally {
      setIsDiscoveringOllamaModels(false);
    }
  }

  async function importOllamaModel(model: OllamaModel) {
    setImportingOllamaModel(model.name);
    setError("");
    try {
      await invoke<DesktopModel>("import_ollama_model", { name: model.name });
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not register this Ollama model.");
    } finally {
      setImportingOllamaModel("");
    }
  }

  function storagePath(fileName: string) {
    if (!modelDirectory.trim()) {
      return "";
    }
    const separator = modelDirectory.includes("\\") ? "\\" : "/";
    return `${modelDirectory.replace(/[\\/]+$/, "")}${separator}${fileName}`;
  }

  async function saveModelDirectory() {
    setIsSavingModelDirectory(true);
    setError("");
    try {
      await invoke<DesktopSettings>("set_model_directory", { path: modelDirectory.trim() });
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not save the model storage folder.");
    } finally {
      setIsSavingModelDirectory(false);
    }
  }

  async function downloadModel() {
    if (!modelUrl.trim() || !downloadPath.trim()) {
      return;
    }
    setIsDownloading(true);
    setError("");
    const transferId = crypto.randomUUID();
    setActiveTransferId(transferId);
    try {
      await invoke<DesktopModel>("download_and_import_model", {
        transferId,
        url: modelUrl.trim(),
        path: downloadPath.trim(),
      });
      setModelUrl("");
      setDownloadPath("");
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not download this model.");
    } finally {
      setActiveTransferId("");
      setIsTransferPaused(false);
      setIsDownloading(false);
    }
  }

  async function discoverRepository() {
    if (!repositoryInput.trim()) {
      return;
    }
    setIsDiscoveringRepository(true);
    setError("");
    try {
      setRepository(await invoke<DesktopRepository>("discover_repository", { repository: repositoryInput.trim() }));
    } catch (cause) {
      setRepository(null);
      setError(cause instanceof Error ? cause.message : "Could not load repository metadata.");
    } finally {
      setIsDiscoveringRepository(false);
    }
  }

  async function downloadArtifact() {
    if (!repository || !selectedArtifact || !artifactDestination.trim()) {
      return;
    }
    setIsDownloadingArtifact(true);
    setError("");
    const transferId = crypto.randomUUID();
    setActiveTransferId(transferId);
    try {
      await invoke<DesktopModel>("download_repository_artifact", {
        transferId,
        repository: repository.id,
        artifactId: selectedArtifact.id,
        destination: artifactDestination.trim(),
      });
      setSelectedArtifact(null);
      setArtifactDestination("");
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not download this model artifact.");
    } finally {
      setActiveTransferId("");
      setIsTransferPaused(false);
      setIsDownloadingArtifact(false);
    }
  }

  async function cancelActiveTransfer() {
    if (!activeTransferId) {
      return;
    }
    setError("");
    try {
      await invoke("cancel_transfer", { transferId: activeTransferId });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not cancel this transfer.");
    }
  }

  async function toggleTransferPause() {
    if (!activeTransferId) {
      return;
    }
    setError("");
    try {
      await invoke(isTransferPaused ? "resume_transfer" : "pause_transfer", { transferId: activeTransferId });
      setIsTransferPaused((paused) => !paused);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not change this transfer.");
    }
  }

  async function runBenchmark() {
    if (!selectedModelId.trim() || !engine?.launch_ready || !enginePath.trim()) {
      return;
    }
    setIsBenchmarking(true);
    setError("");
    try {
      setBenchmark(await invoke<BenchmarkReport>("run_benchmark", {
        modelId: selectedModelId.trim(),
        engine: selectedEngine,
        enginePath: enginePath.trim(),
        runs: benchmarkRuns,
      }));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not complete the local benchmark.");
    } finally {
      setIsBenchmarking(false);
    }
  }

  const selectedArtifactFitsStorage = !selectedArtifact
    || !status
    || selectedArtifact.bytes <= status.hardware.available_storage_bytes;

  async function removeModel(model: DesktopModel) {
    setRemovingModelId(model.id);
    setError("");
    try {
      await invoke<DesktopModel>("remove_model", { id: model.id });
      if (selectedModelId === model.id) {
        setSelectedModelId("");
      }
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not remove this model registration.");
    } finally {
      setRemovingModelId("");
    }
  }

  async function verifyModel(model: DesktopModel) {
    setVerifyingModelId(model.id);
    setError("");
    try {
      await invoke<DesktopModel>("verify_model", { id: model.id });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not verify this model's files.");
    } finally {
      setVerifyingModelId("");
    }
  }

  async function deleteModelFiles() {
    if (!modelPendingDeletion) {
      return;
    }
    const model = modelPendingDeletion;
    setDeletingModelId(model.id);
    setError("");
    try {
      await invoke<DesktopModel>("delete_model_files", { id: model.id });
      if (selectedModelId === model.id) {
        setSelectedModelId("");
      }
      setModelPendingDeletion(null);
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not delete this model's files.");
    } finally {
      setDeletingModelId("");
    }
  }

  async function inspectEngine() {
    if (!enginePath.trim()) {
      return;
    }
    setIsCheckingEngine(true);
    setError("");
    try {
      setEngine(await invoke<EngineInspection>("inspect_engine", { engine: selectedEngine, path: enginePath.trim() }));
    } catch (cause) {
      setEngine(null);
      setError(cause instanceof Error ? cause.message : "Could not inspect this engine.");
    } finally {
      setIsCheckingEngine(false);
    }
  }

  async function saveEnginePreference() {
    if (!enginePath.trim() || !engine?.launch_ready) return;
    setIsSavingEngine(true);
    setError("");
    try {
      await invoke("set_engine_preference", { engine: selectedEngine, path: enginePath.trim() });
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not save the selected engine.");
    } finally { setIsSavingEngine(false); }
  }

  async function installEngine() {
    if (!enginePath.trim() || !engineDownloadUrl.trim() || !engineChecksum.trim()) {
      return;
    }
    setIsInstallingEngine(true);
    setError("");
    try {
      setEngine(await invoke<EngineInspection>("install_engine", {
        engine: selectedEngine,
        url: engineDownloadUrl.trim(),
        checksum: engineChecksum.trim(),
        path: enginePath.trim(),
      }));
      setEngineDownloadUrl("");
      setEngineChecksum("");
    } catch (cause) {
      setEngine(null);
      setError(cause instanceof Error ? cause.message : "Could not install this engine.");
    } finally {
      setIsInstallingEngine(false);
    }
  }

  async function installEngineZip() {
    if (!enginePath.trim() || !engineDownloadUrl.trim() || !engineChecksum.trim() || !engineArchiveMember.trim()) return;
    setIsInstallingEngine(true);
    setError("");
    try {
      setEngine(await invoke<EngineInspection>("install_engine_zip", { engine: selectedEngine, url: engineDownloadUrl.trim(), checksum: engineChecksum.trim(), member: engineArchiveMember.trim(), path: enginePath.trim() }));
      setEngineDownloadUrl("");
      setEngineChecksum("");
      setEngineArchiveMember("");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not install the engine archive.");
      setEngine(null);
    } finally { setIsInstallingEngine(false); }
  }

  async function discoverEngineRelease() {
    setIsDiscoveringEngineRelease(true);
    setError("");
    try {
      setEngineRelease(await invoke<EngineRelease>("discover_engine_release", { engine: selectedEngine }));
    } catch (cause) {
      setEngineRelease(null);
      setError(cause instanceof Error ? cause.message : "Could not read the latest engine release.");
    } finally {
      setIsDiscoveringEngineRelease(false);
    }
  }

  function selectReleaseAsset(asset: EngineReleaseAsset) {
    setEngineDownloadUrl(asset.url);
    setEngineChecksum(asset.sha256 ?? "");
    setEngineArchiveMember("");
  }

  async function startService() {
    if (!selectedModelId.trim() || !enginePath.trim()) {
      return;
    }
    setIsStartingService(true);
    setError("");
    try {
      const service = await invoke<ServiceStart>("start_service", {
        modelId: selectedModelId.trim(),
        engine: selectedEngine,
        enginePath: enginePath.trim(),
        maxConcurrentRequests,
        maxQueuedRequests,
        requestTimeoutSeconds,
        allowLan: lanAccess,
      });
      setServiceKey(service.api_key);
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not start the local service.");
    } finally {
      setIsStartingService(false);
    }
  }

  async function startOllamaService() {
    if (!ollamaModelName.trim()) {
      return;
    }
    setIsStartingService(true);
    setError("");
    try {
      const service = await invoke<ServiceStart>("start_ollama_service", {
        model: ollamaModelName.trim(),
        maxConcurrentRequests,
        maxQueuedRequests,
        requestTimeoutSeconds,
        allowLan: lanAccess,
      });
      setServiceKey(service.api_key);
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not start the Ollama-backed service.");
    } finally {
      setIsStartingService(false);
    }
  }

  async function stopService() {
    setIsStoppingService(true);
    setError("");
    try {
      await invoke("stop_service");
      setServiceKey("");
      await refreshStatus();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not stop the local service.");
    } finally {
      setIsStoppingService(false);
    }
  }

  async function copyToClipboard(value: string, label: string) {
    setError("");
    try {
      await writeText(value);
      setCopied(`${label} copied.`);
    } catch (cause) {
      setCopied("");
      setError(cause instanceof Error ? cause.message : `Could not copy the ${label.toLowerCase()}.`);
    }
  }

  return (
    <AppShell height="auto" variant="surface">
      <Layout
        height="auto"
        contentWidth={960}
        content={
          <LayoutContent label="ForgeServe overview" padding={4}>
            <VStack gap={6}>
              <HStack gap={3} hAlign="between" vAlign="center" wrap="wrap">
                <VStack gap={1}>
                  <Text as="p" type="label" color="accent" weight="semibold">
                    FORGESERVE
                  </Text>
                  <Heading level={1}>Local model hosting</Heading>
                  <Text as="p" color="secondary">
                    Manage models on this computer and expose a local, authenticated API.
                  </Text>
                </VStack>
                <Button label="Refresh status" variant="secondary" onClick={refreshStatus} isLoading={isLoading} />
              </HStack>

                <SegmentedControl label="Workspace area" value={activeWorkspace} onChange={setActiveWorkspace}>
                  <SegmentedControlItem value="dashboard" label="Dashboard" />
                  <SegmentedControlItem value="models" label="Models" />
                  <SegmentedControlItem value="engines" label="Engines" />
                  <SegmentedControlItem value="server" label="Server" />
                  <SegmentedControlItem value="performance" label="Performance" />
                  <SegmentedControlItem value="settings" label="Settings" />
                </SegmentedControl>

                {error ? <Text as="p" color="primary">{error}</Text> : null}

                {activeWorkspace === "dashboard" ? (
                  <>
              <Section variant="transparent" padding={0}>
                <HStack gap={3} wrap="wrap">
                  <Card padding={4} variant="default">
                    <VStack gap={2}>
                      <Text as="p" type="label" color="secondary">
                        Local API
                      </Text>
                      <HStack gap={2} vAlign="center">
                        <Heading level={2}>{status?.server === "degraded" ? "Engine unavailable" : status?.server === "running" ? "Running" : "Stopped"}</Heading>
                        <Badge label={status?.server === "degraded" ? "Needs restart" : status?.server === "running" ? (status.lan_access ? "LAN access" : "Loopback") : "Offline"} variant={status?.server === "degraded" ? "warning" : status?.server === "running" ? "success" : "neutral"} />
                      </HStack>
                      <Text as="p" color="secondary">
                        {status?.server === "degraded" ? status.engine_diagnostic ?? "The gateway is still listening, but its managed engine is not reachable. Stop the service before starting it again." : status?.endpoint ?? "The desktop service is not running."}
                      </Text>
                      {status?.endpoint ? (
                        <Button
                          label="Copy API endpoint"
                          variant="secondary"
                          size="sm"
                          onClick={() => {
                            void copyToClipboard(`${status.endpoint}/v1`, "API endpoint");
                          }}
                        />
                      ) : null}
                      {status?.lan_endpoint ? (
                        <VStack gap={1}>
                          <Text as="p" color="secondary">
                            LAN endpoint: {status.lan_endpoint}
                          </Text>
                          <Button
                            label="Copy LAN endpoint"
                            variant="secondary"
                            size="sm"
                            onClick={() => {
                              void copyToClipboard(`${status.lan_endpoint}/v1`, "LAN API endpoint");
                            }}
                          />
                        </VStack>
                      ) : null}
                    </VStack>
                  </Card>

                  <Card padding={4} variant="default">
                    <VStack gap={2}>
                      <Text as="p" type="label" color="secondary">
                        Request admission
                      </Text>
                      <Heading level={2}>{status?.metrics?.active_requests ?? "—"}</Heading>
                      <Text as="p" color="secondary">
                        {status?.metrics ? `${status.metrics.active_clients} active clients · ${status.metrics.queued_requests} queued · ${status.metrics.completed_requests} completed · ${status.metrics.rejected_requests} rejected` : "Available while the local service is running."}
                      </Text>
                    </VStack>
                  </Card>

                  <Card padding={4} variant="default">
                    <VStack gap={2}>
                      <Text as="p" type="label" color="secondary">
                        Registered models
                      </Text>
                      <Heading level={2}>{status?.installed_models ?? "—"}</Heading>
                      <Text as="p" color="secondary">
                        {status?.installed_models === 1 ? "One model is registered locally." : "Models are registered locally; nothing is downloaded automatically."}
                      </Text>
                    </VStack>
                  </Card>

                  <Card padding={4} variant="default">
                    <VStack gap={2}>
                      <Text as="p" type="label" color="secondary">
                        Available capacity
                      </Text>
                      <Heading level={2}>{status ? formatBytes(status.hardware.available_memory_bytes) : "—"}</Heading>
                      <Text as="p" color="secondary">
                        {status ? `${formatBytes(status.hardware.total_memory_bytes)} RAM total · ${formatBytes(status.hardware.available_storage_bytes)} free storage` : "Refresh to inspect local capacity."}
                      </Text>
                    </VStack>
                  </Card>

                  <Card padding={4} variant="default">
                    <VStack gap={2}>
                      <Text as="p" type="label" color="secondary">
                        GPU capacity
                      </Text>
                      {status?.hardware.gpus.length ? (
                        status.hardware.gpus.map((gpu) => (
                          <VStack key={gpu.name} gap={1}>
                            <Heading level={2}>{formatBytes(gpu.total_vram_bytes)}</Heading>
                            <Text as="p" color="secondary">
                              {gpu.name} · driver {gpu.driver_version ?? "unavailable"}
                            </Text>
                          </VStack>
                        ))
                      ) : (
                        <Text as="p" color="secondary">
                          No NVIDIA GPU was detected through the local hardware utility.
                        </Text>
                      )}
                    </VStack>
                  </Card>
                </HStack>
              </Section>
                  </>
                ) : null}

                {activeWorkspace === "settings" ? (
                  <>
              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Model storage</Heading>
                  <Text as="p" color="secondary">
                    Save an existing local folder to reuse as a starting point for explicit model transfers. This does not move files, download anything, or store credentials.
                  </Text>
                  <FormLayout>
                    <TextInput
                      label="Default model folder"
                      description="Leave this empty to clear the saved folder."
                      value={modelDirectory}
                      onChange={setModelDirectory}
                      placeholder="C:\\Models"
                      width="100%"
                      isDisabled={isSavingModelDirectory}
                      hasAutoCorrect={false}
                      hasSpellCheck={false}
                    />
                    <HStack gap={2} wrap="wrap">
                      <Button label="Browse folder" variant="secondary" onClick={() => { void chooseFolder(setModelDirectory); }} isDisabled={isSavingModelDirectory} />
                      <Button label="Save model folder" variant="secondary" onClick={saveModelDirectory} isLoading={isSavingModelDirectory} />
                    </HStack>
                  </FormLayout>
                </VStack>
              </Section>
                  </>
                ) : null}

                {activeWorkspace === "performance" ? (
                  <>
              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Measure local performance</Heading>
                  <Text as="p" color="secondary">
                    Run one warm-up and a small set of measured requests against the selected local engine. This does not download anything or publish results.
                  </Text>
                  <FormLayout>
                    <NumberInput
                      label="Measured runs"
                      min={1}
                      step={1}
                      value={benchmarkRuns}
                      onChange={setBenchmarkRuns}
                      isIntegerOnly
                      hasNumberSteppers
                      width="100%"
                      isDisabled={isBenchmarking || serviceIsActive}
                    />
                    <HStack gap={2} wrap="wrap">
                      <Button
                        label="Run local benchmark"
                        variant="secondary"
                        onClick={runBenchmark}
                        isLoading={isBenchmarking}
                        isDisabled={serviceIsActive || !selectedModelId.trim() || !engine?.launch_ready}
                      />
                    </HStack>
                  </FormLayout>
                  {benchmark ? (
                    <VStack gap={2}>
                      <Text as="p">Median response time: {benchmark.median_elapsed_ms.toFixed(1)} ms</Text>
                      <Text as="p" color="secondary">{benchmark.median_time_to_first_byte_ms === null ? "Time to first response byte was unavailable." : `Median time to first response byte: ${benchmark.median_time_to_first_byte_ms.toFixed(1)} ms`}</Text>
                      <Text as="p" color="secondary">{benchmark.median_tokens_per_second === null ? "Token throughput was not reported by this engine." : `Median output speed: ${benchmark.median_tokens_per_second.toFixed(1)} tokens/s`}</Text>
                      <List hasDividers edge="flush">
                        {benchmark.runs.map((sample) => (
                          <ListItem
                            key={sample.run}
                            itemKey={String(sample.run)}
                            label={`Run ${sample.run}`}
                            description={`${sample.elapsed_ms.toFixed(1)} ms · ${sample.time_to_first_byte_ms === null ? "first response byte unavailable" : `first response byte ${sample.time_to_first_byte_ms.toFixed(1)} ms`} · ${sample.response_bytes} bytes${sample.tokens_per_second === null ? " · token usage unavailable" : ` · ${sample.tokens_per_second.toFixed(1)} tokens/s`}`}
                          />
                        ))}
                      </List>
                    </VStack>
                  ) : null}
                </VStack>
              </Section>
                  </>
                ) : null}

                {activeWorkspace === "engines" ? (
                  <>
              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Check a local engine</Heading>
                  <Text as="p" color="secondary">
                    Select an independently installed engine, then verify its version and supported local launch flags.
                  </Text>
                  <SegmentedControl
                    label="Inference engine"
                    value={selectedEngine}
                    onChange={(value) => {
                      setSelectedEngine(value);
                      setEngine(null);
                      setEngineRelease(null);
                    }}
                    isDisabled={isCheckingEngine || isInstallingEngine || isDiscoveringEngineRelease || serviceIsActive}
                  >
                    <SegmentedControlItem value="llama.cpp" label="llama.cpp" />
                    <SegmentedControlItem value="rusting-strata" label="RustingStrata" />
                  </SegmentedControl>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault();
                      void inspectEngine();
                    }}
                  >
                    <FormLayout>
                      <TextInput
                        label={`${selectedEngine} executable path`}
                        value={enginePath}
                        onChange={(value) => {
                          setEnginePath(value);
                          setEngine(null);
                        }}
                        placeholder={selectedEngine === "llama.cpp" ? "C:\\Tools\\llama-server.exe" : "C:\\Tools\\rustingstrata.exe"}
                        width="100%"
                        isDisabled={isCheckingEngine || isInstallingEngine || serviceIsActive}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <HStack gap={2}>
                        <Button
                          label="Browse executable"
                          variant="secondary"
                          onClick={() => { void chooseEngineFile(); }}
                          isDisabled={isCheckingEngine || isInstallingEngine || serviceIsActive}
                        />
                        <Button
                          label="Check engine"
                          variant="secondary"
                          type="submit"
                          isLoading={isCheckingEngine}
                          isDisabled={!enginePath.trim()}
                        />
                        <Button label="Save selected engine" variant="secondary" onClick={saveEnginePreference} isLoading={isSavingEngine} isDisabled={!engine?.launch_ready || !enginePath.trim() || serviceIsActive} />
                      </HStack>
                    </FormLayout>
                  </form>
                  <VStack gap={2}>
                    <Text as="p" color="secondary">
                      Check the latest upstream release to prefill a published artifact URL and checksum. This does not download or install anything.
                    </Text>
                    <HStack gap={2} wrap="wrap">
                      <Button
                        label="Find latest release"
                        variant="secondary"
                        onClick={discoverEngineRelease}
                        isLoading={isDiscoveringEngineRelease}
                        isDisabled={isInstallingEngine || serviceIsActive}
                      />
                    </HStack>
                    {engineRelease ? (
                      <VStack gap={2}>
                        <Text as="p">{engineRelease.name} ({engineRelease.tag})</Text>
                        <Text as="p" color="secondary">
                          {engineRelease.published_at ? `Published ${engineRelease.published_at}` : "Published date unavailable"}
                        </Text>
                        <List hasDividers edge="flush">
                          {engineRelease.assets.map((asset) => (
                            <ListItem
                              key={asset.url}
                              itemKey={asset.name}
                              label={asset.name}
                              description={`${formatBytes(asset.bytes)} · ${asset.sha256 ? "SHA-256 available" : "No upstream SHA-256"}`}
                              endContent={<Button label="Use artifact" variant="secondary" onClick={() => selectReleaseAsset(asset)} isDisabled={!asset.sha256 || isInstallingEngine} />}
                            />
                          ))}
                        </List>
                      </VStack>
                    ) : null}
                  </VStack>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault();
                      void installEngine();
                    }}
                  >
                    <FormLayout>
                      <TextInput
                        label="Direct engine binary URL"
                        description="Use an official direct executable URL, not an archive."
                        type="url"
                        value={engineDownloadUrl}
                        onChange={setEngineDownloadUrl}
                        placeholder="https://example.com/engine.exe"
                        width="100%"
                        isDisabled={isInstallingEngine || serviceIsActive}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <TextInput label="ZIP member path" description="Required only when installing a ZIP archive; use the exact executable path inside it." value={engineArchiveMember} onChange={setEngineArchiveMember} placeholder="llama-server.exe" width="100%" isDisabled={isInstallingEngine || serviceIsActive} hasAutoCorrect={false} hasSpellCheck={false} />
                      <TextInput
                        label="Published SHA-256"
                        description="ForgeServe verifies this before it installs the engine."
                        value={engineChecksum}
                        onChange={setEngineChecksum}
                        placeholder="64-character SHA-256"
                        width="100%"
                        isDisabled={isInstallingEngine || serviceIsActive}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <HStack gap={2}>
                        <Button
                          label="Download, verify, and install"
                          variant="secondary"
                          type="submit"
                          isLoading={isInstallingEngine}
                          isDisabled={!enginePath.trim() || !engineDownloadUrl.trim() || !engineChecksum.trim()}
                        />
                        <Button label="Install selected ZIP member" variant="secondary" onClick={installEngineZip} isLoading={isInstallingEngine} isDisabled={!enginePath.trim() || !engineDownloadUrl.trim() || !engineChecksum.trim() || !engineArchiveMember.trim()} />
                      </HStack>
                    </FormLayout>
                  </form>
                  {engine ? (
                    <HStack gap={2} wrap="wrap" vAlign="center">
                      <Badge label={engine.launch_ready ? "Ready to launch" : "Incomplete"} variant={engine.launch_ready ? "success" : "warning"} />
                      <Text as="p" color="secondary">
                        {engine.version}
                      </Text>
                    </HStack>
                  ) : null}
                  {status?.compatibility.filter((record) => record.engine === selectedEngine).map((record) => (
                    <Text key={`${record.engine}-${record.model_id}`} as="p" color="secondary">
                      {record.model_id}: {record.outcome}
                    </Text>
                  ))}
                </VStack>
              </Section>
                  </>
                ) : null}

                {activeWorkspace === "models" ? (
                  <>
              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Import a local model</Heading>
                  <Text as="p" color="secondary">
                    Paste the path to an existing GGUF file. ForgeServe validates and registers it in place; it does not copy or download the file.
                  </Text>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault();
                      void importModel();
                    }}
                  >
                    <FormLayout>
                      <TextInput
                        label="GGUF file path"
                        value={modelPath}
                        onChange={setModelPath}
                        placeholder="C:\\Models\\example.gguf"
                        width="100%"
                        isDisabled={isImporting}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <HStack gap={2}>
                        <Button label="Browse GGUF" variant="secondary" onClick={() => { void chooseGgufFile(); }} isDisabled={isImporting} />
                        <Button
                          label="Import model"
                          variant="primary"
                          type="submit"
                          isLoading={isImporting}
                          isDisabled={!modelPath.trim()}
                        />
                      </HStack>
                    </FormLayout>
                  </form>
                </VStack>
              </Section>

              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Other local models</Heading>
                  <Text as="p" color="secondary">
                    Scan Ollama’s local catalog to find GGUF-backed models already on this computer. Registering a model keeps its files in place and never starts Ollama or downloads anything.
                  </Text>
                  <HStack gap={2} wrap="wrap">
                    <Button
                      label="Scan Ollama models"
                      variant="secondary"
                      onClick={discoverOllamaModels}
                      isLoading={isDiscoveringOllamaModels}
                    />
                  </HStack>
                  {ollamaModels.length ? (
                    <List hasDividers edge="flush">
                      {ollamaModels.map((model) => (
                        <ListItem
                          key={model.name}
                          itemKey={model.name}
                          label={model.name}
                          description={`${formatBytes(model.bytes)} · ${model.can_register_directly ? "Direct GGUF candidate" : "Use its original GGUF release"}`}
                          endContent={
                            <HStack gap={2} wrap="wrap">
                              <Button
                                label="Use through Ollama"
                                variant="secondary"
                                onClick={() => {
                                  setOllamaModelName(model.name);
                                  setServerRoute("ollama");
                                  setActiveWorkspace("server");
                                }}
                                isDisabled={serviceIsActive}
                              />
                              <Button
                                label="Register for local engines"
                                variant="secondary"
                                onClick={() => {
                                  void importOllamaModel(model);
                                }}
                                isLoading={importingOllamaModel === model.name}
                                isDisabled={!model.can_register_directly || Boolean(importingOllamaModel) || serviceIsActive}
                              />
                            </HStack>
                          }
                        />
                      ))}
                    </List>
                  ) : null}
                </VStack>
              </Section>

              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Find GGUF files</Heading>
                  <Text as="p" color="secondary">
                    Paste a public Hugging Face repository URL or identifier to inspect its GGUF files and their advertised sizes. This only reads metadata.
                  </Text>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault();
                      void discoverRepository();
                    }}
                  >
                    <FormLayout>
                      <TextInput
                        label="Hugging Face repository"
                        value={repositoryInput}
                        onChange={(value) => {
                          setRepositoryInput(value);
                          setRepository(null);
                          setSelectedArtifact(null);
                        }}
                        placeholder="owner/model-name"
                        width="100%"
                        isDisabled={isDiscoveringRepository}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <HStack gap={2}>
                        <Button
                          label="Find GGUF files"
                          variant="secondary"
                          type="submit"
                          isLoading={isDiscoveringRepository}
                          isDisabled={!repositoryInput.trim()}
                        />
                      </HStack>
                    </FormLayout>
                  </form>
                  {repository ? (
                    <VStack gap={2}>
                      <Text as="p" color="secondary">
                        {repository.id} · {repository.artifacts.length} GGUF artifacts on {repository.revision}
                      </Text>
                      <List hasDividers edge="flush">
                        {repository.artifacts.map((artifact) => (
                          <ListItem
                            key={artifact.id}
                            itemKey={artifact.id}
                            label={artifact.id}
                            description={`${artifact.files} ${artifact.files === 1 ? "file" : "files"} · ${formatBytes(artifact.bytes)}`}
                            endContent={
                              <Button
                                label="Select artifact"
                                variant="secondary"
                                onClick={() => {
                                  setSelectedArtifact(artifact);
                                }}
                              />
                            }
                          />
                        ))}
                      </List>
                      {selectedArtifact ? (
                        <VStack gap={2}>
                          <Text as="p" color="secondary">
                            {formatBytes(selectedArtifact.bytes)} required · {status ? formatBytes(status.hardware.available_storage_bytes) : "capacity unavailable"} free on the largest mounted volume
                          </Text>
                          {!selectedArtifactFitsStorage ? (
                            <Text as="p" color="primary">
                              This artifact exceeds the currently reported free storage. Free space or select a smaller artifact before downloading.
                            </Text>
                          ) : null}
                          <FormLayout>
                            <TextInput
                              label={`Save ${selectedArtifact.id} to`}
                              value={artifactDestination}
                              onChange={setArtifactDestination}
                              placeholder="C:\\Models\\chosen-artifact"
                              width="100%"
                              isDisabled={isDownloadingArtifact}
                              hasAutoCorrect={false}
                              hasSpellCheck={false}
                            />
                            <HStack gap={2}>
                              <Button
                                label="Browse folder"
                                variant="secondary"
                                onClick={() => { void chooseFolder(setArtifactDestination); }}
                                isDisabled={isDownloadingArtifact}
                              />
                              <Button
                                label="Download selected artifact"
                                variant="primary"
                                onClick={downloadArtifact}
                                isLoading={isDownloadingArtifact}
                                isDisabled={!artifactDestination.trim() || !selectedArtifactFitsStorage}
                              />
                              {modelDirectory.trim() ? (
                                <Button
                                  label="Use saved folder"
                                  variant="secondary"
                                  onClick={() => {
                                    setArtifactDestination(modelDirectory);
                                  }}
                                  isDisabled={isDownloadingArtifact}
                                />
                              ) : null}
                              {isDownloadingArtifact ? (
                                <>
                                  <Button label={isTransferPaused ? "Resume download" : "Pause download"} variant="secondary" onClick={toggleTransferPause} />
                                  <Button label="Cancel download" variant="secondary" onClick={cancelActiveTransfer} />
                                </>
                              ) : null}
                            </HStack>
                          </FormLayout>
                        </VStack>
                      ) : null}
                    </VStack>
                  ) : null}
                </VStack>
              </Section>

              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Download a chosen model</Heading>
                  <Text as="p" color="secondary">
                    Paste a direct GGUF URL and choose where to save it. The transfer begins only when you confirm below and can resume from a partial file.
                  </Text>
                  <form
                    onSubmit={(event) => {
                      event.preventDefault();
                      void downloadModel();
                    }}
                  >
                    <FormLayout>
                      <TextInput
                        label="Direct model URL"
                        value={modelUrl}
                        onChange={setModelUrl}
                        placeholder="https://example.com/model.gguf"
                        width="100%"
                        isDisabled={isDownloading}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <TextInput
                        label="Save GGUF to"
                        value={downloadPath}
                        onChange={setDownloadPath}
                        placeholder="C:\\Models\\chosen-model.gguf"
                        width="100%"
                        isDisabled={isDownloading}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                      <HStack gap={2}>
                        <Button label="Browse folder" variant="secondary" onClick={() => { void chooseFolder((folder) => setDownloadPath(`${folder.replace(/[\\/]+$/, "")}${folder.includes("\\") ? "\\" : "/"}model.gguf`)); }} isDisabled={isDownloading} />
                        <Button
                          label="Download and import"
                          variant="secondary"
                          type="submit"
                          isLoading={isDownloading}
                          isDisabled={!modelUrl.trim() || !downloadPath.trim()}
                        />
                        {modelDirectory.trim() ? (
                          <Button
                            label="Use saved folder"
                            variant="secondary"
                            onClick={() => {
                              setDownloadPath(storagePath("model.gguf"));
                            }}
                            isDisabled={isDownloading}
                          />
                        ) : null}
                        {isDownloading ? (
                          <>
                            <Button label={isTransferPaused ? "Resume download" : "Pause download"} variant="secondary" onClick={toggleTransferPause} />
                            <Button label="Cancel download" variant="secondary" onClick={cancelActiveTransfer} />
                          </>
                        ) : null}
                      </HStack>
                    </FormLayout>
                  </form>
                </VStack>
              </Section>

              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <HStack gap={2} hAlign="between" vAlign="center" wrap="wrap">
                    <Heading level={2}>Local models</Heading>
                    <Text as="p" color="secondary">
                      {status?.installed_models ?? "—"} registered
                    </Text>
                  </HStack>
                  {status?.models.length ? (
                    <List hasDividers edge="flush">
                      {status.models.map((model) => (
                        <ListItem
                          key={model.id}
                          itemKey={model.id}
                          label={model.display_name}
                          description={`${model.id} · ${formatBytes(model.bytes)} · RAM: ${model.fit.memory} (minimum ${formatBytes(model.fit.minimum_ram_bytes)}, recommended ${formatBytes(model.fit.recommended_ram_bytes)})${model.fit.gpu ? ` · GPU: ${model.fit.gpu} (minimum ${formatBytes(model.fit.minimum_vram_bytes)})` : " · GPU: not detected"}${model.externally_managed ? " · files managed by another application" : ""}`}
                          endContent={
                            <HStack gap={2} wrap="wrap">
                              <Button
                                label="Use with server"
                                variant="primary"
                                onClick={() => {
                                  setSelectedModelId(model.id);
                                  setActiveWorkspace("server");
                                }}
                                isDisabled={serviceIsActive || Boolean(removingModelId) || Boolean(deletingModelId)}
                              />
                              <Button
                                label="Verify files"
                                variant="secondary"
                                onClick={() => {
                                  void verifyModel(model);
                                }}
                                isLoading={verifyingModelId === model.id}
                                isDisabled={Boolean(removingModelId) || Boolean(deletingModelId) || Boolean(verifyingModelId)}
                              />
                              <Button
                                label="Remove registration"
                                variant="secondary"
                                onClick={() => {
                                  void removeModel(model);
                                }}
                                isLoading={removingModelId === model.id}
                                isDisabled={serviceIsActive || Boolean(removingModelId) || Boolean(deletingModelId) || Boolean(verifyingModelId)}
                              />
                              {!model.externally_managed ? (
                                <Button
                                  label="Delete files"
                                  variant="destructive"
                                  onClick={() => {
                                    setModelPendingDeletion(model);
                                  }}
                                  isDisabled={serviceIsActive || Boolean(removingModelId) || Boolean(deletingModelId) || Boolean(verifyingModelId)}
                                />
                              ) : null}
                            </HStack>
                          }
                        />
                      ))}
                    </List>
                  ) : (
                    <Text as="p" color="secondary">
                      No models are registered yet. Import a GGUF file you already have to make it available here.
                    </Text>
                  )}
                </VStack>
              </Section>

                  </>
                ) : null}

                {activeWorkspace === "server" ? (
                  <>
              <Section dividers={["top"]} padding={0} paddingBlockStart={4}>
                <VStack gap={3}>
                  <Heading level={2}>Run locally</Heading>
                  <Text as="p" color="secondary">
                    Use a registered GGUF with a checked local engine, or explicitly proxy a model that is already running in Ollama. The endpoint binds only to this computer.
                  </Text>
                  <FormLayout>
                    <SegmentedControl label="Service route" value={serverRoute} onChange={setServerRoute}>
                      <SegmentedControlItem value="native" label="Native engine" />
                      <SegmentedControlItem value="ollama" label="Use Ollama" />
                    </SegmentedControl>
                    {serverRoute === "native" ? (
                    <TextInput
                      label="Registered model ID"
                      value={selectedModelId}
                      onChange={setSelectedModelId}
                      width="100%"
                      isDisabled={serviceIsActive || isStartingService}
                    />
                    ) : (
                      <TextInput
                        label="Installed Ollama model"
                        description="Use the exact name shown by Scan Ollama models. ForgeServe will not start, stop, or download it."
                        value={ollamaModelName}
                        onChange={setOllamaModelName}
                        placeholder="qwen3:latest"
                        width="100%"
                        isDisabled={serviceIsActive || isStartingService}
                        hasAutoCorrect={false}
                        hasSpellCheck={false}
                      />
                    )}
                    <NumberInput
                      label="Maximum concurrent requests"
                      description="Keep this low for a responsive local engine."
                      min={1}
                      step={1}
                      value={maxConcurrentRequests}
                      onChange={setMaxConcurrentRequests}
                      isIntegerOnly
                      hasNumberSteppers
                      width="100%"
                      isDisabled={serviceIsActive || isStartingService}
                    />
                    <NumberInput label="Maximum queued requests" description="Set 0 to reject excess requests immediately." min={0} step={1} value={maxQueuedRequests} onChange={setMaxQueuedRequests} isIntegerOnly hasNumberSteppers width="100%" isDisabled={serviceIsActive || isStartingService} />
                    <NumberInput
                      label="Upstream timeout"
                      description="Time ForgeServe waits for the local engine before returning an error."
                      min={1}
                      step={1}
                      units="seconds"
                      value={requestTimeoutSeconds}
                      onChange={setRequestTimeoutSeconds}
                      isIntegerOnly
                      hasNumberSteppers
                      width="100%"
                      isDisabled={serviceIsActive || isStartingService}
                    />
                    <Switch
                      label="Allow LAN access"
                      description="Only enable this on a trusted network. Every client still needs the session API key."
                      value={lanAccess}
                      onChange={setLanAccess}
                      isDisabled={serviceIsActive || isStartingService}
                    />
                    {lanAccess ? (
                      <Text as="p" color="secondary">
                        The gateway will listen on every local network interface at port 9931. Share this computer’s trusted-network IP and the copied key only with authorized clients.
                      </Text>
                    ) : null}
                    <HStack gap={2} wrap="wrap">
                      {serviceIsActive ? (
                        <Button label="Stop service" variant="secondary" onClick={stopService} isLoading={isStoppingService} />
                      ) : (
                        <Button
                          label={serverRoute === "ollama" ? "Start Ollama-backed service" : "Start local service"}
                          variant="primary"
                          onClick={serverRoute === "ollama" ? startOllamaService : startService}
                          isLoading={isStartingService}
                          isDisabled={serverRoute === "ollama" ? !ollamaModelName.trim() : !selectedModelId.trim() || !engine?.launch_ready}
                        />
                      )}
                    </HStack>
                  </FormLayout>
                  {serviceKey ? (
                    <VStack gap={2}>
                      <Text as="p" color="secondary">
                        API key for this session: {serviceKey}
                      </Text>
                      <Button
                        label="Copy API key"
                        variant="secondary"
                        size="sm"
                        onClick={() => {
                          void copyToClipboard(serviceKey, "API key");
                        }}
                      />
                    </VStack>
                  ) : null}
                  {copied ? <Text as="p" color="secondary">{copied}</Text> : null}
                </VStack>
              </Section>
                  </>
                ) : null}
            </VStack>
          </LayoutContent>
        }
      />
      <AlertDialog
        isOpen={Boolean(modelPendingDeletion)}
        onOpenChange={(isOpen) => {
          if (!isOpen && !deletingModelId) {
            setModelPendingDeletion(null);
          }
        }}
        title="Delete local model files?"
        description={modelPendingDeletion ? `This permanently deletes every registered GGUF file for ${modelPendingDeletion.display_name} and removes it from ForgeServe.` : ""}
        actionLabel="Delete files"
        onAction={() => {
          void deleteModelFiles();
        }}
        isActionLoading={Boolean(deletingModelId)}
      />
    </AppShell>
  );
}

export default App;
