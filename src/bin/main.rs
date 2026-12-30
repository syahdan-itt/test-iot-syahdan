#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_net::{Runner, StackResources};
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    gpio::{Level, Output, OutputConfig},
    ram,
    rng::Rng,
    timer::timg::TimerGroup,
};
use esp_println::println;
use esp_radio::wifi::{
    AuthenticationMethodConfig,
    Config,
    Interface,
    WifiController,
    sta::StationConfig,
};
use static_cell::StaticCell;
use wifi_app::mqtt::{self, mqtt_task};

esp_bootloader_esp_idf::esp_app_desc!();

const SSID: &str = env!("SSID");
const PASSWORD: &str = env!("PASSWORD");

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    // heap untuk driver WiFi
    esp_alloc::heap_allocator!(#[ram(reclaimed)] size: 98768);
    esp_alloc::heap_allocator!(size: 36 * 1024);

    // LED biru onboard ESP32 DevKit V1 ada di GPIO2 (aktif HIGH)
    let led = Output::new(p.GPIO2, Level::Low, OutputConfig::default());

    // scheduler harus jalan sebelum radio diinit
    let timg0 = TimerGroup::new(p.TIMG0);
    esp_rtos::start(timg0.timer0);

    let mut controller = WifiController::new(p.WIFI, Default::default()).unwrap();
    let station = Config::Station(
        StationConfig::default()
            .with_ssid(SSID.try_into().unwrap())
            .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
                PASSWORD.try_into().unwrap(),
            )),
    );
    controller.set_config(&station).unwrap();

    static RESOURCES: StaticCell<StackResources<4>> = StaticCell::new();
    let rng = Rng::new();
    let seed = ((rng.random() as u64) << 32) | rng.random() as u64;

    let (stack, runner) = embassy_net::new(
        Interface::station(),
        embassy_net::Config::dhcpv4(Default::default()),
        RESOURCES.init(StackResources::new()),
        seed,
    );

    spawner.spawn(net_task(runner).unwrap());
    spawner.spawn(wifi_task(controller, led).unwrap());

    stack.wait_config_up().await;
    if let Some(cfg) = stack.config_v4() {
        println!("IP: {}", cfg.address);
    }

    spawner.spawn(mqtt_task(stack).unwrap());

    loop {
        Timer::after(Duration::from_secs(5)).await;
    }
}

#[embassy_executor::task]
async fn wifi_task(mut controller: WifiController<'static>, mut led: Output<'static>) {
    loop {
        if !controller.is_connected() {
            led.set_low();
            match controller.connect_async().await {
                Ok(_) => println!("WiFi connected"),
                Err(e) => println!("Gagal connect: {:?}", e),
            }
        }

        if controller.is_connected() {
            // Kedip-kedip saat WiFi tersambung
            led.toggle();
            Timer::after(Duration::from_millis(300)).await;
        } else {
            led.set_low();
            Timer::after(Duration::from_secs(3)).await;
        }
    }
}

#[embassy_executor::task]
async fn net_task(mut runner: Runner<'static, Interface>) {
    runner.run().await
}
